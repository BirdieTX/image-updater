//! Shared logic for the image-updater frontends (GTK and Qt) and the helper.
//!
//! The frontends do not run `rpm-ostree` or `bootc` directly. They start
//! `image-updater-helper`, show its output, and read two kinds of lines:
//!
//! * progress lines from `rpm-ostree upgrade` or `bootc upgrade`
//!   (see [`parse_progress`]), and
//! * one result line that the helper writes at the end
//!   (see [`parse_result`]).
//!
//! This keeps the GTK and Qt frontends small and identical in behavior.

use std::fs;
use std::path::{Path, PathBuf};

pub mod config;
pub mod hooks;
pub mod term;
pub use config::{BackendChoice, Config};

/// The application ID. The Qt frontend adds `.Qt`.
pub const APP_ID: &str = "io.github.birdietx.ImageUpdater";

/// Directory for the helper. The spec file can change it at build time.
pub const LIBEXEC_DIR: &str = match option_env!("IMAGE_UPDATER_LIBEXECDIR") {
    Some(dir) => dir,
    None => "/usr/libexec/image-updater",
};

pub const ICON_UPDATE: &str = "update";
pub const ICON_READY: &str = "ready";
pub const ICON_OK: &str = "ok";
pub const ICON_WARNING: &str = "warning";
pub const ICON_STOPPED: &str = "stopped";

/// Prefix of the result line that the helper writes last.
pub const RESULT_PREFIX: &str = "image-updater-result: ";

/// Prefix of the "live output" lines that the helper writes for bootc.
/// Each one holds the current progress bar lines, which replace the
/// previous ones. An empty live line clears the live area.
pub const LIVE_PREFIX: &str = "image-updater-live: ";

/// Separates the lines inside one live line (ASCII unit separator).
const LIVE_SEPARATOR: char = '\u{1f}';

/// True for lines that are for the frontend only. The frontends do not
/// show these lines in Details.
pub fn is_protocol_line(line: &str) -> bool {
    line.starts_with(RESULT_PREFIX) || line.starts_with(LIVE_PREFIX)
}

/// Makes one live line from the current progress bar lines.
pub fn live_line(lines: &[String]) -> String {
    let body: Vec<&str> = lines.iter().map(|l| l.as_str()).collect();
    format!("{LIVE_PREFIX}{}", body.join(&LIVE_SEPARATOR.to_string()))
}

/// Reads a live line. Gives the lines to show (empty = clear the live area).
pub fn parse_live(line: &str) -> Option<Vec<String>> {
    let body = line.trim_end_matches(['\r', '\n']).strip_prefix(LIVE_PREFIX)?;
    if body.is_empty() {
        return Some(Vec::new());
    }
    Some(body.split(LIVE_SEPARATOR).map(str::to_string).collect())
}

/// The update tool that the helper runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    RpmOstree,
    Bootc,
}

impl Backend {
    pub fn as_str(self) -> &'static str {
        match self {
            Backend::RpmOstree => "rpm-ostree",
            Backend::Bootc => "bootc",
        }
    }

    pub fn from_name(name: &str) -> Option<Backend> {
        match name.trim() {
            "rpm-ostree" => Some(Backend::RpmOstree),
            "bootc" => Some(Backend::Bootc),
            _ => None,
        }
    }

    /// `bootc upgrade` must run as root. `rpm-ostree upgrade` uses its
    /// own polkit rules, so it can run as the desktop user.
    pub fn needs_root(self) -> bool {
        matches!(self, Backend::Bootc)
    }
}

/// The result of one update run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A new deployment is staged. A restart installs it.
    Staged,
    /// No update is available.
    UpToDate,
    /// A pre-update hook stopped the update.
    HookFailed(String),
    /// The update failed.
    Failed(String),
}

impl Outcome {
    /// The text for the result line. It is one line.
    pub fn to_line(&self) -> String {
        let body = match self {
            Outcome::Staged => "staged".to_string(),
            Outcome::UpToDate => "up-to-date".to_string(),
            Outcome::HookFailed(m) => format!("hook-failed {}", one_line(m)),
            Outcome::Failed(m) => format!("failed {}", one_line(m)),
        };
        format!("{RESULT_PREFIX}{body}")
    }

    /// Short title for the status page.
    pub fn title(&self) -> &'static str {
        match self {
            Outcome::Staged => "Update ready",
            Outcome::UpToDate => "Your system is up to date",
            Outcome::HookFailed(_) => "The update was stopped",
            Outcome::Failed(_) => "Update failed",
        }
    }

    /// Description for the status page.
    pub fn description(&self) -> String {
        match self {
            Outcome::Staged => "Restart the computer to install the update.".into(),
            Outcome::UpToDate => "No updates are available.".into(),
            Outcome::HookFailed(m) | Outcome::Failed(m) => {
                if m.is_empty() {
                    "Open Details for more information.".into()
                } else {
                    format!("{m}\nOpen Details for more information.")
                }
            }
        }
    }

    /// Freedesktop icon name for the status page.
    pub fn icon(&self) -> &'static str {
        match self {
            Outcome::Staged => ICON_READY,
            Outcome::UpToDate => ICON_OK,
            Outcome::HookFailed(_) => ICON_STOPPED,
            Outcome::Failed(_) => ICON_WARNING,
        }
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Reads the result line that the helper writes last.
pub fn parse_result(line: &str) -> Option<Outcome> {
    let body = line.trim_end().strip_prefix(RESULT_PREFIX)?;
    let (kind, message) = body.split_once(' ').unwrap_or((body, ""));
    let message = message.trim().to_string();
    match kind {
        "staged" => Some(Outcome::Staged),
        "up-to-date" => Some(Outcome::UpToDate),
        "hook-failed" => Some(Outcome::HookFailed(message)),
        "failed" => Some(Outcome::Failed(message)),
        _ => None,
    }
}

/// Gives the outcome when the helper stops without a result line.
/// `pkexec` uses exit code 126 when the user cancels the password dialog.
pub fn outcome_from_exit(code: i32) -> Outcome {
    match code {
        126 => Outcome::Failed("Authentication was cancelled.".into()),
        127 => Outcome::Failed("Authentication failed or the helper is missing.".into()),
        _ => Outcome::Failed(format!("The helper stopped with exit code {code}.")),
    }
}

/// A change to the progress bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Progress {
    /// The bar pulses. Used while checking and while installing.
    Pulse,
    /// Downloading layer `current` of `total` (1-based).
    Layer { current: u32, total: u32 },
    /// The bar pulses. `bootc upgrade` stays here until it is done.
    Downloading { total: u32 },
}

impl Progress {
    /// The bar fill, from 0.0 to 0.9. The last 10% is for installing.
    pub fn fraction(&self) -> Option<f64> {
        match *self {
            Progress::Layer { current, total } if total > 0 => {
                Some((current - 1) as f64 / total as f64 * 0.9)
            }
            _ => None,
        }
    }

    pub fn label(&self) -> String {
        match *self {
            Progress::Layer { current, total } => format!("Downloading layer {current} of {total}"),
            Progress::Downloading { total } => format!("Downloading {total} layers…"),
            Progress::Pulse => "Installing updates…".into(),
        }
    }
}

/// Reads progress from one output line of `rpm-ostree upgrade` or
/// `bootc upgrade`. Returns `None` if the line does not change the bar.
pub fn parse_progress(line: &str) -> Option<Progress> {
    let line = line.trim();
    let (done, total) = match fetch_step(line) {
        Some(step) => step,
        None => {
            let total = layers_needed(line)?;
            return (total > 0).then_some(Progress::Downloading { total });
        }
    };
    if total == 0 {
        return None;
    }
    if done < total {
        Some(Progress::Layer { current: done + 1, total })
    } else {
        Some(Progress::Pulse)
    }
}

/// Reads the number from lines such as
/// "ostree chunk layers needed: Y (Z GB)" (rpm-ostree) or
/// "layers already present: X; layers needed: Y (Z GB)" (bootc).
fn layers_needed(line: &str) -> Option<u32> {
    let (_, rest) = line.split_once("layers needed:")?;
    rest.split_whitespace().next()?.trim_end_matches([',', ';']).parse().ok()
}

/// Reads lines such as "[X/Y] Fetching layer 0000000… (X GB)...done".
/// Gives (X, Y): the number of complete layers and the total.
fn fetch_step(line: &str) -> Option<(u32, u32)> {
    let rest = line.strip_prefix('[')?;
    let (numbers, text) = rest.split_once(']')?;
    if !text.trim_start().starts_with("Fetching") {
        return None;
    }
    let (done, total) = numbers.split_once('/')?;
    Some((done.trim().parse().ok()?, total.trim().parse().ok()?))
}

/// The effective user ID of this process.
pub fn euid() -> u32 {
    // SAFETY: geteuid has no preconditions and cannot fail.
    unsafe { libc::geteuid() }
}

/// Path of the helper. `IMAGE_UPDATER_HELPER` changes it (for development).
pub fn helper_path() -> PathBuf {
    std::env::var_os("IMAGE_UPDATER_HELPER")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(LIBEXEC_DIR).join("image-updater-helper"))
}

/// The command that a frontend starts. For bootc it adds `pkexec`.
pub fn helper_argv(backend: Backend) -> Vec<String> {
    let mut argv = Vec::new();
    if backend.needs_root() && euid() != 0 {
        argv.push("pkexec".to_string());
    }
    argv.push(helper_path().to_string_lossy().into_owned());
    argv.push("--backend".into());
    argv.push(backend.as_str().into());
    argv
}

/// Window title: the `title` setting, or "<os-release NAME> Updates".
pub fn window_title(config: &Config) -> String {
    if let Some(title) = &config.title {
        return title.clone();
    }
    os_release_value("NAME")
        .map(|name| format!("{name} Updates"))
        .unwrap_or_else(|| "System Updates".into())
}

pub fn os_pretty_name() -> Option<String> {
    os_release_value("PRETTY_NAME").or_else(|| os_release_value("NAME"))
}
fn os_release_value(key: &str) -> Option<String> {
    let text = fs::read_to_string("/etc/os-release")
        .or_else(|_| fs::read_to_string("/usr/lib/os-release"))
        .ok()?;
    text.lines().find_map(|line| {
        let (k, v) = line.split_once('=')?;
        (k.trim() == key).then(|| v.trim().trim_matches(['"', '\'']).to_string())
    })
}

/// The command that opens the "restart" dialog of the desktop, or
/// restarts the computer. GNOME and KDE Plasma show their own dialog.
pub fn reboot_argv() -> Vec<String> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_uppercase();
    let v = |args: &[&str]| args.iter().map(|s| s.to_string()).collect::<Vec<_>>();

    if desktop.contains("GNOME") && in_path("gnome-session-quit") {
        return v(&["gnome-session-quit", "--reboot"]);
    }
    if desktop.contains("KDE") {
        for qdbus in ["qdbus6", "qdbus-qt6", "qdbus"] {
            if in_path(qdbus) {
                return v(&[qdbus, "org.kde.LogoutPrompt", "/LogoutPrompt", "promptReboot"]);
            }
        }
    }
    v(&["systemctl", "reboot"])
}

/// True if `program` is an executable file in `PATH`.
pub fn in_path(program: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let Some(path) = std::env::var_os("PATH") else { return false };
    std::env::split_paths(&path).any(|dir| {
        fs::metadata(dir.join(program))
            .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    })
}

/// Starts the helper and calls `on_line` for each output line (stdout and
/// stderr together, in order). Blocks until the helper stops. Gives the
/// exit code. Frontends call this from a worker thread.
pub fn run_blocking(argv: &[String], mut on_line: impl FnMut(&str)) -> Result<i32, String> {
    use std::io::{BufRead, BufReader};
    use std::os::unix::process::ExitStatusExt;
    use std::process::{Command, Stdio};

    let (reader, writer) = std::io::pipe().map_err(|e| e.to_string())?;
    let writer2 = writer.try_clone().map_err(|e| e.to_string())?;
    let mut child = {
        let mut command = Command::new(&argv[0]);
        command
            .args(&argv[1..])
            .stdin(Stdio::null())
            .stdout(writer)
            .stderr(writer2);
        command.spawn().map_err(|e| format!("Could not start {}: {e}", argv[0]))?
        // `command` is dropped here. This closes our copies of the write
        // end, so the read loop stops when the helper stops.
    };

    for line in BufReader::new(reader).lines() {
        match line {
            Ok(line) => on_line(&line),
            Err(e) => {
                on_line(&format!("Read error: {e}"));
                break;
            }
        }
    }

    let status = child.wait().map_err(|e| e.to_string())?;
    Ok(status.code().unwrap_or_else(|| 128 + status.signal().unwrap_or(0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rpm_ostree_layers() {
        assert_eq!(
            parse_progress("ostree chunk layers needed: 12 (1.1 GB)"),
            Some(Progress::Downloading { total: 12 })
        );
        assert_eq!(
            parse_progress("[3/12] Fetching layer 7a2b1c… (54.1 MB)...done"),
            Some(Progress::Layer { current: 4, total: 12 })
        );
        assert_eq!(parse_progress("[12/12] Fetching layer abc...done"), Some(Progress::Pulse));
        assert_eq!(parse_progress("Staging deployment...done"), None);
    }

    #[test]
    fn bootc_layers() {
        assert_eq!(
            parse_progress("layers already present: 60; layers needed: 5 (300.0 MB)"),
            Some(Progress::Downloading { total: 5 })
        );
        assert_eq!(parse_progress("layers already present: 65; layers needed: 0 (0 B)"), None);
    }

    #[test]
    fn live_round_trip() {
        let lines = vec!["Fetching layers ## 3/44".to_string(), " \u{2514} Fetching 10 MiB/70 MiB".to_string()];
        let line = live_line(&lines);
        assert!(is_protocol_line(&line));
        assert!(!line.contains('\n'));
        assert_eq!(parse_live(&line), Some(lines));
        assert_eq!(parse_live(&live_line(&[])), Some(vec![]));
        assert_eq!(parse_live("normal output"), None);
    }

    #[test]
    fn result_round_trip() {
        for o in [
            Outcome::Staged,
            Outcome::UpToDate,
            Outcome::HookFailed("verify-provenance exited with code 1".into()),
            Outcome::Failed("rpm-ostree upgrade exited with code 1".into()),
        ] {
            assert_eq!(parse_result(&o.to_line()), Some(o));
        }
        assert_eq!(parse_result("random line"), None);
    }

    #[test]
    fn run_blocking_merges_output() {
        let argv: Vec<String> = ["sh", "-c", "echo out; echo err >&2; exit 4"]
            .iter().map(|s| s.to_string()).collect();
        let mut lines = Vec::new();
        let code = run_blocking(&argv, |l| lines.push(l.to_string())).unwrap();
        assert_eq!(code, 4);
        assert_eq!(lines, ["out", "err"]);
    }

    #[test]
    fn result_is_one_line() {
        let line = Outcome::Failed("a\nb".into()).to_line();
        assert!(!line.contains('\n'));
    }
}
