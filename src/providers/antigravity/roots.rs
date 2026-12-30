use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::{Scan, read_dir_sorted};

const T3CODE_PROFILE_SETS: [&str; 2] = ["userdata", "dev"];
const TILDE_PREFIXES: &[&str] = &["~/"];
/// T3 Code expands a backslash after the tilde on every platform.
const T3CODE_TILDE_PREFIXES: &[&str] = &["~/", r"~\"];

/// Environment settings that move the folders where Antigravity and the apps that run it
/// keep data. `None` means unset; values are as read from the environment.
#[derive(Debug, Default)]
pub struct HostDirs {
    pub xdg_config_home: Option<PathBuf>,
    pub app_data: Option<PathBuf>,
    pub orca_user_data: Option<PathBuf>,
    pub t3code_home: Option<PathBuf>,
}

/// Every existing folder that can hold Antigravity `annotations/`, `conversations/` and
/// `brain/`, each listed once however many paths lead to it. Mirrors ccusage's default
/// discovery, so that the sessions it prices have metadata.
pub(super) fn data_roots(
    home: &Path,
    hosts: &HostDirs,
    warnings: &mut Vec<String>,
    scan: Scan,
) -> Vec<PathBuf> {
    let config_home = hosts
        .xdg_config_home
        .clone()
        .unwrap_or_else(|| home.join(".config"));
    let app_data = hosts
        .app_data
        .clone()
        .unwrap_or_else(|| home.join("AppData/Roaming"));

    let mut roots = subdirs(&home.join(".gemini"), warnings, scan);
    roots.retain(|dir| {
        dir.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("antigravity"))
    });
    roots.push(home.join(".config/antigravity"));
    roots.push(config_home.join("antigravity"));

    let orca_dirs = hosts
        .orca_user_data
        .as_deref()
        .and_then(|value| expand_tilde(value, home, TILDE_PREFIXES))
        .into_iter()
        .chain([
            home.join("Library/Application Support/orca"),
            config_home.join("orca"),
            app_data.join("orca"),
        ]);
    for orca in orca_dirs {
        roots.extend(subdirs(&orca.join("agy-sessions"), warnings, scan));
    }
    // Orca on Windows uses this when its data folder is on another drive.
    roots.extend(subdirs(&home.join(".gemini/sessions"), warnings, scan));

    let t3code_homes = hosts
        .t3code_home
        .as_deref()
        .and_then(|value| expand_tilde(value, home, T3CODE_TILDE_PREFIXES))
        .into_iter()
        .chain([home.join(".t3")]);
    for t3code in t3code_homes {
        for profile_set in T3CODE_PROFILE_SETS {
            let profiles = t3code.join(profile_set).join("providers/antigravity");
            roots.extend(
                subdirs(&profiles, warnings, scan)
                    .into_iter()
                    .map(|profile| profile.join("antigravity-acp")),
            );
        }
    }

    let mut seen = HashSet::new();
    roots.retain(|root| {
        // A path that cannot be canonicalized is still read, under its own name.
        !scan.cancelled()
            && root.is_dir()
            && seen.insert(fs::canonicalize(root).unwrap_or_else(|_| root.clone()))
    });
    roots
}

fn subdirs(dir: &Path, warnings: &mut Vec<String>, scan: Scan) -> Vec<PathBuf> {
    if !dir.is_dir() {
        return Vec::new();
    }
    let mut paths = read_dir_sorted(dir, warnings, scan);
    paths.retain(|path| !scan.cancelled() && path.is_dir());
    paths
}

/// Read a directory setting as its app does: trimmed, with a leading tilde meaning the
/// home directory. `None` for a blank value. Non-UTF-8 values are taken as they are.
fn expand_tilde(value: &Path, home: &Path, prefixes: &[&str]) -> Option<PathBuf> {
    let Some(text) = value.to_str().map(str::trim) else {
        return Some(value.to_path_buf());
    };
    if text.is_empty() {
        return None;
    }
    if text == "~" {
        return Some(home.to_path_buf());
    }
    let below_home = prefixes.iter().find_map(|prefix| text.strip_prefix(prefix));
    Some(match below_home {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(text),
    })
}
