//! image-updater-helper
//!
//! Runs the pre-update hooks, then `rpm-ostree upgrade` or `bootc upgrade`,
//! then checks for a staged deployment. It writes all output to stdout and
//! writes one result line at the end (see `image_updater_core::parse_result`).
//!
//! For bootc, the frontends start this program with `pkexec`, so it can run
//! as root. For that reason it accepts only one option, `--backend`, and it
//! runs only programs at fixed paths and hooks from root-owned directories.
//!
//! Exit codes: 0 = staged or up to date, 1 = failed, 2 = bad arguments,
//! 3 = a hook stopped the update.

use image_updater_core::{Backend, Outcome, euid, hooks};
use std::io::{self, Write};
use std::os::fd::AsFd;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, ExitCode, ExitStatus, Stdio};

const RPM_OSTREE: &str = "/usr/bin/rpm-ostree";
const BOOTC: &str = "/usr/bin/bootc";

fn main() -> ExitCode {
    let backend = match parse_args() {
        Ok(b) => b,
        Err(message) => {
            eprintln!("image-updater-helper: {message}");
            eprintln!("Usage: image-updater-helper --backend rpm-ostree|bootc");
            return ExitCode::from(2);
        }
    };

    let outcome = run(backend);
    println!("{}", outcome.to_line());
    let _ = io::stdout().flush();

    ExitCode::from(match outcome {
        Outcome::Staged | Outcome::UpToDate => 0,
        Outcome::Failed(_) => 1,
        Outcome::HookFailed(_) => 3,
    })
}

fn parse_args() -> Result<Backend, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [flag, name] if flag == "--backend" => {
            Backend::from_name(name).ok_or_else(|| format!("unknown backend '{name}'"))
        }
        [flag] if flag.starts_with("--backend=") => {
            let name = &flag["--backend=".len()..];
            Backend::from_name(name).ok_or_else(|| format!("unknown backend '{name}'"))
        }
        _ => Err("expected exactly one --backend option".into()),
    }
}

fn run(backend: Backend) -> Outcome {
    let as_root = euid() == 0;
    if backend.needs_root() && !as_root {
        return Outcome::Failed(format!("{} must run as root.", backend.as_str()));
    }

    // 1. Pre-update hooks.
    if let Err(message) = run_hooks(backend, as_root) {
        println!("\n{message}");
        println!("The update was not started.");
        return Outcome::HookFailed(message);
    }

    // 2. The update.
    let (program, args): (&str, &[&str]) = match backend {
        Backend::RpmOstree => (RPM_OSTREE, &["upgrade"]),
        Backend::Bootc => (BOOTC, &["upgrade"]),
    };
    if !Path::new(program).exists() {
        return Outcome::Failed(format!("{program} is not installed."));
    }
    println!("Checking for updates with {} {}...\n", backend.as_str(), args.join(" "));
    match run_child(Command::new(program).args(args)) {
        Ok(status) if status.success() => {}
        Ok(status) => {
            return Outcome::Failed(format!("{} upgrade {}.", backend.as_str(), describe(status)));
        }
        Err(e) => return Outcome::Failed(format!("Could not start {program}: {e}")),
    }

    // 3. Is a deployment staged?
    match has_staged_update(backend) {
        Ok(true) => Outcome::Staged,
        Ok(false) => Outcome::UpToDate,
        Err(e) => Outcome::Failed(format!("Could not read the update status: {e}")),
    }
}

fn run_hooks(backend: Backend, as_root: bool) -> Result<(), String> {
    let found = hooks::find_hooks();
    if found.is_empty() {
        return Ok(());
    }

    // Check all hooks before running any of them.
    for hook in &found {
        hooks::check_hook(hook, as_root).map_err(|e| format!("Cannot run pre-update hook: {e}"))?;
    }

    for hook in &found {
        let name = hook.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        println!("==> Running pre-update hook: {}", hook.display());
        let mut command = Command::new(hook);
        command
            .env("IMAGE_UPDATER_BACKEND", backend.as_str())
            .env("IMAGE_UPDATER_VERSION", env!("CARGO_PKG_VERSION"));
        match run_child(&mut command) {
            Ok(status) if status.success() => println!("==> {name}: passed\n"),
            Ok(status) => return Err(format!("Pre-update hook {name} {}.", describe(status))),
            Err(e) => return Err(format!("Could not start pre-update hook {name}: {e}")),
        }
    }
    Ok(())
}

/// Runs a child process. Its stdout and stderr go to our stdout, so the
/// frontend sees all lines in the correct order.
fn run_child(command: &mut Command) -> io::Result<ExitStatus> {
    io::stdout().flush()?;
    let out = io::stdout().as_fd().try_clone_to_owned()?;
    let err = out.try_clone()?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err))
        .status()
}

fn describe(status: ExitStatus) -> String {
    match (status.code(), status.signal()) {
        (Some(code), _) => format!("exited with code {code}"),
        (None, Some(signal)) => format!("was stopped by signal {signal}"),
        _ => "failed".into(),
    }
}

fn has_staged_update(backend: Backend) -> Result<bool, String> {
    let output = match backend {
        Backend::RpmOstree => Command::new(RPM_OSTREE).args(["status", "--json"]).output(),
        Backend::Bootc => Command::new(BOOTC).args(["status", "--format=json"]).output(),
    }
    .map_err(|e| e.to_string())?;

    if !output.status.success() {
        return Err(format!("{} status {}", backend.as_str(), describe(output.status)));
    }
    let status: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    Ok(staged_in_status(backend, &status))
}

fn staged_in_status(backend: Backend, status: &serde_json::Value) -> bool {
    match backend {
        // rpm-ostree status --json | jq -e '.deployments[] | select(.staged == true)'
        Backend::RpmOstree => status["deployments"]
            .as_array()
            .is_some_and(|list| list.iter().any(|d| d["staged"] == true)),
        // bootc status --format=json | jq -e '.status.staged != null'
        Backend::Bootc => !status["status"]["staged"].is_null(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn staged_detection() {
        let rpm = json!({"deployments": [{"staged": true}, {"staged": false}]});
        assert!(staged_in_status(Backend::RpmOstree, &rpm));
        let rpm = json!({"deployments": [{"booted": true}]});
        assert!(!staged_in_status(Backend::RpmOstree, &rpm));

        let bootc = json!({"status": {"staged": {"image": {}}, "booted": {}}});
        assert!(staged_in_status(Backend::Bootc, &bootc));
        let bootc = json!({"status": {"staged": null, "booted": {}}});
        assert!(!staged_in_status(Backend::Bootc, &bootc));
    }
}
