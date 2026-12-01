use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use chrono::{DateTime, FixedOffset, Utc};

use crate::metadata::{Agent, Metadata, SessionKey, SessionMetadata};
use crate::providers::stale;
use crate::timestamps::Timestamp;

const PBTXT_HEAD_BYTES: usize = 4096;
const BRAIN_HEAD_BYTES: usize = 2048;
const TITLE_CHARS: usize = 60;
const CLI_FALLBACK_TITLE: &str = "(antigravity-cli)";

/// Collect Antigravity IDE & CLI session metadata from `~/.gemini/antigravity*`,
/// returning any degraded-metadata warnings.
pub fn collect_antigravity(
    home: &Path,
    since: Option<Timestamp>,
    meta: &mut Metadata,
) -> Vec<String> {
    let mut warnings = Vec::new();
    let gemini_dir = home.join(".gemini");
    if !gemini_dir.is_dir() {
        return warnings;
    }
    let roots: Vec<PathBuf> = read_dir_sorted(&gemini_dir, &mut warnings)
        .into_iter()
        .filter(|p| {
            p.is_dir()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("antigravity"))
        })
        .collect();

    for root in roots {
        let is_cli = root
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.contains("antigravity-cli"));
        collect_annotations(&root, meta, &mut warnings);
        collect_conversations(&root, is_cli, since, meta, &mut warnings);
        collect_brain(&root, meta, &mut warnings);
    }
    warnings
}

fn read_dir_sorted(dir: &Path, warnings: &mut Vec<String>) -> Vec<PathBuf> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) => {
            warnings.push(format!(
                "antigravity: failed to read directory {}: {err}",
                dir.display()
            ));
            return Vec::new();
        }
    };
    let mut paths = Vec::new();
    for entry_result in entries {
        match entry_result {
            Ok(entry) => paths.push(entry.path()),
            Err(err) => warnings.push(format!(
                "antigravity: failed to read directory entry in {}: {err}",
                dir.display()
            )),
        }
    }
    paths.sort();
    paths
}

fn read_prefix(path: &Path, limit: usize, warnings: &mut Vec<String>) -> Option<Vec<u8>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) => {
            warnings.push(format!(
                "antigravity: failed to read {}: {err}",
                path.display()
            ));
            return None;
        }
    };
    let mut buf = Vec::new();
    if let Err(err) = file.take(limit as u64).read_to_end(&mut buf) {
        warnings.push(format!(
            "antigravity: failed to read {}: {err}",
            path.display()
        ));
        return None;
    }
    Some(buf)
}

fn record_title(meta: &mut Metadata, id: &str, title: String) {
    meta.record(
        SessionKey {
            agent: Agent::Antigravity,
            id: id.to_string(),
        },
        SessionMetadata {
            title: Some(title),
            ..SessionMetadata::default()
        },
    );
}

fn collect_annotations(root: &Path, meta: &mut Metadata, warnings: &mut Vec<String>) {
    let dir = root.join("annotations");
    if !dir.is_dir() {
        return;
    }
    for path in read_dir_sorted(&dir, warnings) {
        if path.extension().and_then(|e| e.to_str()) != Some("pbtxt") {
            continue;
        }
        let Some(sid) = path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let Some(bytes) = read_prefix(&path, PBTXT_HEAD_BYTES, warnings) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let Some(raw_title) = extract_pbtxt_title(&text) else {
            continue;
        };
        let unescaped = unescape_pbtxt(raw_title);
        let trimmed = unescaped.trim();
        if !trimmed.is_empty() {
            record_title(meta, sid, trimmed.chars().take(TITLE_CHARS).collect());
        }
    }
}

fn collect_conversations(
    root: &Path,
    is_cli: bool,
    since: Option<Timestamp>,
    meta: &mut Metadata,
    warnings: &mut Vec<String>,
) {
    let dir = root.join("conversations");
    let Some(utc_offset) = FixedOffset::east_opt(0) else {
        return;
    };
    if !dir.is_dir() {
        return;
    }
    for db in read_dir_sorted(&dir, warnings) {
        if db.extension().and_then(|e| e.to_str()) != Some("db") || stale(&db, since) {
            continue;
        }
        let Some(sid) = db
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let st = match fs::metadata(&db) {
            Ok(st) => st,
            Err(err) => {
                warnings.push(format!(
                    "antigravity: failed to stat {}: {err}",
                    db.display()
                ));
                continue;
            }
        };
        let mtime = match st.modified() {
            Ok(mtime) => mtime,
            Err(err) => {
                warnings.push(format!(
                    "antigravity: failed to read mtime for {}: {err}",
                    db.display()
                ));
                continue;
            }
        };
        let born = st.created().unwrap_or(mtime);
        let key = SessionKey {
            agent: Agent::Antigravity,
            id: sid.to_string(),
        };
        meta.record(
            key.clone(),
            SessionMetadata {
                started: Some(DateTime::<Utc>::from(born).with_timezone(&utc_offset)),
                updated: Some(DateTime::<Utc>::from(mtime).with_timezone(&utc_offset)),
                ..SessionMetadata::default()
            },
        );
        // Note: SQLite swarm-title query awaits rusqlite dependency approval
        let has_title = meta.get(&key).and_then(|r| r.title.as_ref()).is_some();
        if !has_title && is_cli {
            record_title(meta, sid, CLI_FALLBACK_TITLE.to_string());
        }
    }
}

fn collect_brain(root: &Path, meta: &mut Metadata, warnings: &mut Vec<String>) {
    let brain_dir = root.join("brain");
    if !brain_dir.is_dir() {
        return;
    }
    for subdir in read_dir_sorted(&brain_dir, warnings)
        .into_iter()
        .filter(|p| p.is_dir())
    {
        for path in read_dir_sorted(&subdir, warnings) {
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let path_str = path.to_string_lossy();
            let Some(uuid) = extract_first_uuid(&path_str) else {
                continue;
            };
            let key = SessionKey {
                agent: Agent::Antigravity,
                id: uuid.to_string(),
            };
            if meta.get(&key).and_then(|r| r.title.as_ref()).is_some() {
                continue;
            }
            let Some(bytes) = read_prefix(&path, BRAIN_HEAD_BYTES, warnings) else {
                continue;
            };
            let head = String::from_utf8_lossy(&bytes);
            for line in head.lines() {
                if let Some(heading) = line.trim().strip_prefix("# ") {
                    let title: String = heading.chars().take(TITLE_CHARS).collect();
                    if !title.is_empty() {
                        record_title(meta, uuid, title);
                    }
                    break;
                }
            }
        }
    }
}

fn extract_pbtxt_title(text: &str) -> Option<&str> {
    let mut rest = text;
    let mut base = 0;
    while let Some(pos) = rest.find("title:") {
        let abs = base + pos;
        let boundary_ok = abs == 0
            || (!text.as_bytes()[abs - 1].is_ascii_alphanumeric()
                && text.as_bytes()[abs - 1] != b'_');
        let after_key = &rest[pos + "title:".len()..];
        if boundary_ok && let Some(inner) = after_key.trim_start().strip_prefix('"') {
            let mut chars = inner.char_indices();
            while let Some((idx, ch)) = chars.next() {
                match ch {
                    '\\' => {
                        chars.next();
                    }
                    '"' => return Some(&inner[..idx]),
                    _ => {}
                }
            }
            return None;
        }
        base = abs + "title:".len();
        rest = after_key;
    }
    None
}

fn unescape_pbtxt(raw: &str) -> String {
    let mut out = Vec::with_capacity(raw.len());
    let mut bytes = raw.as_bytes();
    while !bytes.is_empty() {
        if bytes[0] != b'\\' {
            out.push(bytes[0]);
            bytes = &bytes[1..];
            continue;
        }
        if bytes.len() == 1 {
            out.push(b'\\');
            break;
        }
        match bytes[1] {
            b'n' => {
                out.push(b'\n');
                bytes = &bytes[2..];
            }
            b'r' => {
                out.push(b'\r');
                bytes = &bytes[2..];
            }
            b't' => {
                out.push(b'\t');
                bytes = &bytes[2..];
            }
            b'a' => {
                out.push(0x07);
                bytes = &bytes[2..];
            }
            b'b' => {
                out.push(0x08);
                bytes = &bytes[2..];
            }
            b'f' => {
                out.push(0x0C);
                bytes = &bytes[2..];
            }
            b'v' => {
                out.push(0x0B);
                bytes = &bytes[2..];
            }
            b'\\' => {
                out.push(b'\\');
                bytes = &bytes[2..];
            }
            b'"' => {
                out.push(b'"');
                bytes = &bytes[2..];
            }
            b'\'' => {
                out.push(b'\'');
                bytes = &bytes[2..];
            }
            b'?' => {
                out.push(b'?');
                bytes = &bytes[2..];
            }
            b'0'..=b'7' => {
                let len = bytes[1..]
                    .iter()
                    .take(3)
                    .take_while(|b| matches!(b, b'0'..=b'7'))
                    .count();
                let val = u32::from_str_radix(std::str::from_utf8(&bytes[1..1 + len]).unwrap(), 8)
                    .unwrap();
                out.push(val as u8);
                bytes = &bytes[1 + len..];
            }
            b'x' => {
                let len = bytes[2..]
                    .iter()
                    .take(2)
                    .take_while(|b| b.is_ascii_hexdigit())
                    .count();
                if len > 0 {
                    out.push(
                        u8::from_str_radix(std::str::from_utf8(&bytes[2..2 + len]).unwrap(), 16)
                            .unwrap(),
                    );
                    bytes = &bytes[2 + len..];
                } else {
                    out.extend_from_slice(b"\\x");
                    bytes = &bytes[2..];
                }
            }
            b'u' | b'U' => {
                let width = if bytes[1] == b'u' { 4 } else { 8 };
                let digits = bytes
                    .get(2..2 + width)
                    .filter(|s| s.iter().all(|b| b.is_ascii_hexdigit()));
                if let Some(hex) = digits
                    && let Some(cp) = u32::from_str_radix(std::str::from_utf8(hex).unwrap(), 16)
                        .ok()
                        .and_then(char::from_u32)
                {
                    let mut buf = [0u8; 4];
                    out.extend_from_slice(cp.encode_utf8(&mut buf).as_bytes());
                    bytes = &bytes[2 + width..];
                } else {
                    out.extend_from_slice(&[b'\\', bytes[1]]);
                    bytes = &bytes[2..];
                }
            }
            other => {
                out.extend_from_slice(&[b'\\', other]);
                bytes = &bytes[2..];
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn extract_first_uuid(text: &str) -> Option<&str> {
    const UUID_LEN: usize = 36;
    const HYPHENS: [usize; 4] = [8, 13, 18, 23];
    let bytes = text.as_bytes();
    for slice in bytes.windows(UUID_LEN) {
        let valid = slice.iter().enumerate().all(|(i, &b)| {
            if HYPHENS.contains(&i) {
                b == b'-'
            } else {
                matches!(b, b'0'..=b'9' | b'a'..=b'f')
            }
        });
        if valid {
            return std::str::from_utf8(slice).ok();
        }
    }
    None
}
