pub mod antigravity;
pub mod claude;
pub mod codex;

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};

use crate::timestamps::Timestamp;

pub use antigravity::{HostDirs, collect_antigravity};
pub use claude::collect_claude;
pub use codex::collect_codex;

pub(crate) fn collect_jsonl_files(
    provider: &str,
    dir: &Path,
    paths: &mut Vec<PathBuf>,
    warnings: &mut Vec<String>,
) {
    let is_jsonl = |path: &Path| path.extension().is_some_and(|ext| ext == "jsonl");
    collect_files(provider, dir, &is_jsonl, paths, warnings);
}

/// Recursively collect the files under `dir` that `is_wanted` accepts.
pub(crate) fn collect_files(
    provider: &str,
    dir: &Path,
    is_wanted: &dyn Fn(&Path) -> bool,
    paths: &mut Vec<PathBuf>,
    warnings: &mut Vec<String>,
) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) => {
            warnings.push(format!(
                "{provider}: failed to read directory {}: {err}",
                dir.display()
            ));
            return;
        }
    };
    for entry_result in entries {
        let entry = match entry_result {
            Ok(entry) => entry,
            Err(err) => {
                warnings.push(format!(
                    "{provider}: failed to read directory entry in {}: {err}",
                    dir.display()
                ));
                continue;
            }
        };
        let path = entry.path();
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(err) => {
                warnings.push(format!(
                    "{provider}: failed to inspect {}: {err}",
                    path.display()
                ));
                continue;
            }
        };
        if file_type.is_dir() {
            collect_files(provider, &path, is_wanted, paths, warnings);
        } else if is_wanted(&path) {
            paths.push(path);
        }
    }
}

/// Returns true if `path` has a modification time strictly before `since`.
/// Returns false if `since` is `None` or if the modification time cannot be read.
pub(crate) fn stale(path: &Path, since: Option<Timestamp>) -> bool {
    let Some(cutoff) = since else {
        return false;
    };
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    let Ok(mtime) = meta.modified() else {
        return false;
    };
    DateTime::<Utc>::from(mtime) < cutoff.with_timezone(&Utc)
}
