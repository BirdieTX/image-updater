//! Pre-update hooks.
//!
//! A hook is an executable file in one of these directories:
//!
//! * `/usr/lib/image-updater/pre-update.d/` (packages and image makers)
//! * `/etc/image-updater/pre-update.d/` (administrators)
//!
//! The helper runs all hooks in name order before the update. If a hook
//! gives an exit code that is not 0, the helper does not start the update.
//!
//! A file in `/etc` replaces a file with the same name in `/usr/lib`.
//! A link to `/dev/null` in `/etc` disables the hook in `/usr/lib`.
//!
//! The helper "fails closed": if it finds a hook that it cannot run
//! (not executable, or unsafe permissions when the helper runs as root),
//! it does not start the update.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

pub const VENDOR_HOOK_DIR: &str = "/usr/lib/image-updater/pre-update.d";
pub const ADMIN_HOOK_DIR: &str = "/etc/image-updater/pre-update.d";

/// Merges directories in the systemd "drop-in" style. Returns the paths in
/// name order. A later directory replaces a file with the same name.
/// Files that are links to `/dev/null` are removed from the result.
pub fn merge_dirs(dirs: &[&Path], keep: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let mut by_name: BTreeMap<String, PathBuf> = BTreeMap::new();
    for dir in dirs {
        let Ok(entries) = fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || !keep(&name) {
                continue;
            }
            by_name.insert(name, entry.path());
        }
    }
    by_name.into_values().filter(|p| !is_masked(p)).collect()
}

fn is_masked(path: &Path) -> bool {
    fs::canonicalize(path).map(|p| p == Path::new("/dev/null")).unwrap_or(false)
}

/// Finds the hooks in the system directories.
pub fn find_hooks() -> Vec<PathBuf> {
    find_hooks_in(&[Path::new(VENDOR_HOOK_DIR), Path::new(ADMIN_HOOK_DIR)])
}

pub fn find_hooks_in(dirs: &[&Path]) -> Vec<PathBuf> {
    // Skip editor backup files and files that package updates leave.
    merge_dirs(dirs, |name| {
        !name.ends_with('~')
            && !name.ends_with(".rpmnew")
            && !name.ends_with(".rpmsave")
            && !name.ends_with(".rpmorig")
    })
}

/// Makes sure that the helper can safely run the hook.
/// When `as_root` is true, the file must be owned by root and must not be
/// writable by group or others. This stops a normal user from adding
/// code that runs as root.
pub fn check_hook(path: &Path, as_root: bool) -> Result<(), String> {
    let meta = fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("{} is not a file", path.display()));
    }
    let mode = meta.permissions().mode();
    if mode & 0o111 == 0 {
        return Err(format!("{} is not executable", path.display()));
    }
    if as_root {
        if meta.uid() != 0 {
            return Err(format!("{} is not owned by root", path.display()));
        }
        if mode & 0o022 != 0 {
            return Err(format!("{} is writable by group or others", path.display()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_override_and_mask() {
        let root = std::env::temp_dir().join(format!("image-updater-hooks-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let vendor = root.join("usr");
        let admin = root.join("etc");
        fs::create_dir_all(&vendor).unwrap();
        fs::create_dir_all(&admin).unwrap();

        for name in ["20-b", "10-a", "30-c", "10-a~", ".hidden"] {
            fs::write(vendor.join(name), "#!/bin/sh\n").unwrap();
        }
        fs::write(admin.join("20-b"), "#!/bin/sh\n").unwrap();
        std::os::unix::fs::symlink("/dev/null", admin.join("30-c")).unwrap();

        let hooks = find_hooks_in(&[&vendor, &admin]);
        assert_eq!(hooks, vec![vendor.join("10-a"), admin.join("20-b")]);

        // Not executable: rejected.
        assert!(check_hook(&hooks[0], false).is_err());
        fs::set_permissions(&hooks[0], fs::Permissions::from_mode(0o755)).unwrap();
        assert!(check_hook(&hooks[0], false).is_ok());
        // Group-writable: rejected when the helper runs as root.
        fs::set_permissions(&hooks[0], fs::Permissions::from_mode(0o775)).unwrap();
        assert!(check_hook(&hooks[0], true).is_err());

        fs::remove_dir_all(root).unwrap();
    }
}
