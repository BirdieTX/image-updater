//! Settings.
//!
//! 1. `/usr/lib/image-updater/conf.d/*.conf` (packages and image makers)
//! 2. `/etc/image-updater/conf.d/*.conf` (administrators)
//! 3. `/etc/image-updater/image-updater.conf` (administrators)
//!
//! Files in each directory are read in name order. If `/etc/image-updater/conf.d`
//! has a file with the same name as a file in `/usr/lib/image-updater/conf.d`,
//! only the `/etc` file is read. A link to `/dev/null` disables a file.
//!
//! Format: one `key = value` per line. Lines that start with `#` are comments.
//!
//! Keys:
//! * `backend` — `auto` (default), `rpm-ostree` or `bootc`
//! * `title` — the window title

use crate::Backend;
use std::fs;
use std::path::{Path, PathBuf};

pub const VENDOR_CONF_DIR: &str = "/usr/lib/image-updater/conf.d";
pub const ADMIN_CONF_DIR: &str = "/etc/image-updater/conf.d";
pub const ADMIN_CONF_FILE: &str = "/etc/image-updater/image-updater.conf";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BackendChoice {
    /// rpm-ostree on rpm-ostree systems, else bootc.
    #[default]
    Auto,
    Fixed(Backend),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    pub backend: BackendChoice,
    pub title: Option<String>,
    /// Problems found while reading. The frontends show them in Details.
    pub warnings: Vec<String>,
}

impl Config {
    /// Reads the settings from the system directories.
    pub fn load() -> Config {
        Config::load_from(Path::new(VENDOR_CONF_DIR), Path::new(ADMIN_CONF_DIR), Path::new(ADMIN_CONF_FILE))
    }

    pub fn load_from(vendor_dir: &Path, admin_dir: &Path, admin_file: &Path) -> Config {
        let mut config = Config::default();
        for file in config_files(vendor_dir, admin_dir).into_iter().chain([admin_file.to_path_buf()]) {
            if let Ok(text) = fs::read_to_string(&file) {
                config.apply(&text, &file);
            }
        }
        config
    }

    fn apply(&mut self, text: &str, file: &Path) {
        for (number, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                self.warn(file, number, "expected key = value");
                continue;
            };
            let value = value.trim().trim_matches('"');
            match key.trim() {
                "backend" => match value {
                    "auto" => self.backend = BackendChoice::Auto,
                    other => match Backend::from_name(other) {
                        Some(b) => self.backend = BackendChoice::Fixed(b),
                        None => self.warn(file, number, "backend must be auto, rpm-ostree or bootc"),
                    },
                },
                "title" => self.title = (!value.is_empty()).then(|| value.to_string()),
                other => self.warn(file, number, &format!("unknown key '{other}'")),
            }
        }
    }

    fn warn(&mut self, file: &Path, number: usize, text: &str) {
        self.warnings.push(format!("{}:{}: {text}", file.display(), number + 1));
    }

    /// The backend to use on this system.
    pub fn resolve_backend(&self) -> Backend {
        match self.backend {
            BackendChoice::Fixed(b) => b,
            BackendChoice::Auto => {
                let rpm_ostree_system = Path::new("/run/ostree-booted").exists()
                    && Path::new("/usr/bin/rpm-ostree").exists();
                if rpm_ostree_system { Backend::RpmOstree } else { Backend::Bootc }
            }
        }
    }
}

/// Lists `*.conf` files in name order. A file in `admin_dir` replaces a
/// file with the same name in `vendor_dir`.
fn config_files(vendor_dir: &Path, admin_dir: &Path) -> Vec<PathBuf> {
    crate::hooks::merge_dirs(&[vendor_dir, admin_dir], |name| name.ends_with(".conf"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("image-updater-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn later_files_win() {
        let root = temp_dir("conf");
        let vendor = root.join("vendor");
        let admin = root.join("admin");
        fs::create_dir_all(&vendor).unwrap();
        fs::create_dir_all(&admin).unwrap();
        fs::write(vendor.join("50-bootc.conf"), "backend = bootc\n").unwrap();
        fs::write(vendor.join("60-title.conf"), "title = \"Bluebird Updates\"\n").unwrap();

        let c = Config::load_from(&vendor, &admin, &root.join("none.conf"));
        assert_eq!(c.backend, BackendChoice::Fixed(Backend::Bootc));
        assert_eq!(c.title.as_deref(), Some("Bluebird Updates"));

        // The admin file replaces the vendor file with the same name.
        fs::write(admin.join("50-bootc.conf"), "backend = rpm-ostree\n").unwrap();
        let c = Config::load_from(&vendor, &admin, &root.join("none.conf"));
        assert_eq!(c.backend, BackendChoice::Fixed(Backend::RpmOstree));

        // A link to /dev/null disables the vendor file.
        fs::remove_file(admin.join("50-bootc.conf")).unwrap();
        std::os::unix::fs::symlink("/dev/null", admin.join("50-bootc.conf")).unwrap();
        let c = Config::load_from(&vendor, &admin, &root.join("none.conf"));
        assert_eq!(c.backend, BackendChoice::Auto);
        assert!(c.warnings.is_empty());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn bad_lines_give_warnings() {
        let mut c = Config::default();
        c.apply("backend = dnf\nnonsense\ncolour = blue\n", Path::new("x.conf"));
        assert_eq!(c.backend, BackendChoice::Auto);
        assert_eq!(c.warnings.len(), 3);
    }
}
