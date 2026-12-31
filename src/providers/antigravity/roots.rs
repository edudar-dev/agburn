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

pub(super) struct Root {
    pub path: PathBuf,
    pub source: Option<&'static str>,
}

impl Root {
    /// Preserve CLI titles for variant folder names without guessing their source app.
    pub fn uses_cli_fallback(&self) -> bool {
        self.path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.contains("antigravity-cli"))
    }
}

const CLI: &str = "Antigravity CLI";
const IDE: &str = "Antigravity IDE";

/// Every existing folder that can hold Antigravity `annotations/`, `conversations/` and
/// `brain/`, each listed once however many paths lead to it. Mirrors ccusage's default
/// discovery, so that the sessions it prices have metadata.
pub(super) fn data_roots(
    home: &Path,
    hosts: &HostDirs,
    warnings: &mut Vec<String>,
    scan: Scan,
) -> Vec<Root> {
    let config_home = hosts
        .xdg_config_home
        .clone()
        .unwrap_or_else(|| home.join(".config"));
    let app_data = hosts
        .app_data
        .clone()
        .unwrap_or_else(|| home.join("AppData/Roaming"));

    let mut roots = Vec::new();
    for path in subdirs(&home.join(".gemini"), warnings, scan) {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let source = match name {
            "antigravity" | "antigravity-ide" => Some(IDE),
            "antigravity-cli" => Some(CLI),
            "antigravity-acp" => Some("Antigravity ACP"),
            _ if name.starts_with("antigravity") => None,
            _ => continue,
        };
        roots.push(Root { path, source });
    }
    for path in [
        home.join(".config/antigravity"),
        config_home.join("antigravity"),
    ] {
        roots.push(Root {
            path,
            source: Some(IDE),
        });
    }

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
    let mut slots = subdirs(&home.join(".gemini/sessions"), warnings, scan);
    for orca in orca_dirs {
        slots.extend(subdirs(&orca.join("agy-sessions"), warnings, scan));
    }
    roots.extend(slots.into_iter().map(|path| Root {
        path,
        source: Some("Orca"),
    }));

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
                    .map(|profile| Root {
                        path: profile.join("antigravity-acp"),
                        source: Some("T3 Code"),
                    }),
            );
        }
    }

    let mut seen = HashSet::new();
    roots.retain(|root| {
        // A path that cannot be canonicalized is still read, under its own name.
        !scan.cancelled()
            && root.path.is_dir()
            && seen.insert(fs::canonicalize(&root.path).unwrap_or_else(|_| root.path.clone()))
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
