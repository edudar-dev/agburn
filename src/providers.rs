pub mod antigravity;
pub mod claude;
pub mod codex;

use std::fs;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{DateTime, Utc};

use crate::timestamps::Timestamp;

pub use antigravity::{HostDirs, collect_antigravity};
pub use claude::collect_claude;
pub use codex::collect_codex;

/// Only the first invocation's flags can establish an agent launch.
fn invocation_args(text: &str) -> impl Iterator<Item = &str> {
    text.split(['|', '&', ';', '\n'])
        .next()
        .unwrap_or("")
        .split_whitespace()
        .map(|arg| arg.trim_matches(['\'', '"']))
        .take_while(|arg| *arg != "--")
}

/// Cancellation shared by the refresh and its metadata readers.
#[derive(Clone, Copy, Default)]
pub struct Scan<'a>(pub Option<&'a Arc<AtomicBool>>);

impl Scan<'_> {
    pub fn cancelled(self) -> bool {
        self.0.is_some_and(|flag| flag.load(Ordering::Acquire))
    }

    fn read_all(self, reader: &mut dyn BufRead, contents: &mut Vec<u8>) -> io::Result<()> {
        if self.0.is_none() {
            return reader.read_to_end(contents).map(|_| ());
        }
        while !self.cancelled() {
            let bytes = reader.fill_buf()?;
            if bytes.is_empty() {
                break;
            }
            contents.extend_from_slice(bytes);
            let count = bytes.len();
            reader.consume(count);
        }
        Ok(())
    }

    // A single JSONL record can span many buffers. Never return a partial
    // record on cancellation, even if it happens to contain valid JSON.
    fn read_line(self, reader: &mut dyn BufRead, line: &mut Vec<u8>) -> io::Result<usize> {
        if self.0.is_none() {
            return reader.read_until(b'\n', line);
        }
        while !self.cancelled() {
            let bytes = match reader.fill_buf() {
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                result => result?,
            };
            let end = bytes.iter().position(|&byte| byte == b'\n');
            let count = end.map_or(bytes.len(), |index| index + 1);
            line.extend_from_slice(&bytes[..count]);
            reader.consume(count);
            if count == 0 || end.is_some() {
                return Ok(line.len());
            }
        }
        Ok(0)
    }
}

pub(crate) fn collect_jsonl_files(
    provider: &str,
    dir: &Path,
    paths: &mut Vec<PathBuf>,
    warnings: &mut Vec<String>,
    scan: Scan,
) {
    let is_jsonl = |path: &Path| path.extension().is_some_and(|ext| ext == "jsonl");
    collect_files(provider, dir, &is_jsonl, paths, warnings, scan);
}

/// Recursively collect the files under `dir` that `is_wanted` accepts.
pub(crate) fn collect_files(
    provider: &str,
    dir: &Path,
    is_wanted: &dyn Fn(&Path) -> bool,
    paths: &mut Vec<PathBuf>,
    warnings: &mut Vec<String>,
    scan: Scan,
) {
    if scan.cancelled() {
        return;
    }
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
        if scan.cancelled() {
            return;
        }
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
            collect_files(provider, &path, is_wanted, paths, warnings, scan);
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

/// Decode a local workspace URI without resolving it against the filesystem.
pub(super) fn file_uri(uri: &[u8]) -> Option<PathBuf> {
    let mut bytes = uri.strip_prefix(b"file://")?;
    if !bytes.starts_with(b"/") || bytes.starts_with(b"//") {
        return None;
    }
    let mut decoded = Vec::new();
    while let Some((&byte, rest)) = bytes.split_first() {
        bytes = rest;
        if byte == b'%' {
            let escape = std::str::from_utf8(bytes.get(..2)?).ok()?;
            decoded.push(u8::from_str_radix(escape, 16).ok()?);
            bytes = &bytes[2..];
        } else {
            decoded.push(byte);
        }
    }
    let path = std::str::from_utf8(&decoded).ok()?;
    if path.contains('\0') {
        return None;
    }
    #[cfg(windows)]
    let path = path.strip_prefix('/')?;
    Some(path.into())
}
