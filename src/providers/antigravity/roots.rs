use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::read_dir_sorted;

/// Environment settings that move the folders where Antigravity keeps data. `None` means
/// unset; values are as read from the environment.
#[derive(Debug, Default)]
pub struct HostDirs {
    pub xdg_config_home: Option<PathBuf>,
}

/// Every existing folder that can hold Antigravity `annotations/`, `conversations/` and
/// `brain/`, each listed once however many paths lead to it. Mirrors ccusage's default
/// discovery, so that the sessions it prices have metadata.
pub(super) fn data_roots(
    home: &Path,
    hosts: &HostDirs,
    warnings: &mut Vec<String>,
) -> Vec<PathBuf> {
    let config_home = hosts
        .xdg_config_home
        .clone()
        .unwrap_or_else(|| home.join(".config"));

    let mut roots = subdirs(&home.join(".gemini"), warnings);
    roots.retain(|dir| {
        dir.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("antigravity"))
    });
    roots.push(home.join(".config/antigravity"));
    roots.push(config_home.join("antigravity"));

    let mut seen = HashSet::new();
    roots.retain(|root| {
        // A path that cannot be canonicalized is still read, under its own name.
        root.is_dir() && seen.insert(fs::canonicalize(root).unwrap_or_else(|_| root.clone()))
    });
    roots
}

fn subdirs(dir: &Path, warnings: &mut Vec<String>) -> Vec<PathBuf> {
    if !dir.is_dir() {
        return Vec::new();
    }
    let mut paths = read_dir_sorted(dir, warnings);
    paths.retain(|path| path.is_dir());
    paths
}
