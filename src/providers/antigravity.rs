mod commands;
mod prompt;
mod roots;
mod starts;
mod workers;

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, FixedOffset, Utc};
use rusqlite::{Connection, OpenFlags, types::ValueRef};

use crate::metadata::{Agent, Metadata, SessionKey, SessionMetadata};
use crate::providers::Scan;
use crate::providers::stale;
use crate::timestamps::Timestamp;

pub use roots::HostDirs;

const PBTXT_HEAD_BYTES: usize = 4096;
const BRAIN_HEAD_BYTES: usize = 2048;
const TITLE_CHARS: usize = 60;
const CLI_FALLBACK_TITLE: &str = "(antigravity-cli)";
const SQLITE_BUSY_TIMEOUT_MS: u64 = 500;
const SWARM_MARKER: &[u8] = b"Native swarm worker";
const SWARM_MAX_NAME_LEN: usize = 46;
const SWARM_MAX_GAP_BYTES: usize = 4;
const UUID_LEN: usize = 36;
const UUID_HYPHENS: [usize; 4] = [8, 13, 18, 23];
const PARENT_TAG: &[u8] = b"\x2a\x24";
const ROOT_TAG: &[u8] = b"\x32\x24";

/// Collect Antigravity IDE & CLI session metadata from the home directory and the folders
/// of the apps that run it, returning any degraded-metadata warnings.
pub fn collect_antigravity(
    home: &Path,
    hosts: &HostDirs,
    since: Option<Timestamp>,
    meta: &mut Metadata,
) -> Vec<String> {
    scan_antigravity(home, hosts, since, meta, Scan::default())
}

/// Stop collecting when the refresh is cancelled.
pub fn scan_antigravity(
    home: &Path,
    hosts: &HostDirs,
    since: Option<Timestamp>,
    meta: &mut Metadata,
    scan: Scan,
) -> Vec<String> {
    let mut warnings = Vec::new();
    if scan.cancelled() {
        return warnings;
    }
    let roots = roots::data_roots(home, hosts, &mut warnings, scan);
    for root in &roots {
        if scan.cancelled() {
            return warnings;
        }
        collect_annotations(root, meta, &mut warnings, scan);
    }
    let prompts = collect_conversations(&roots, since, meta, &mut warnings, scan);
    for root in &roots {
        if scan.cancelled() {
            break;
        }
        collect_brain(root, meta, &mut warnings, scan);
    }
    for (key, title) in prompts {
        if scan.cancelled() {
            break;
        }
        if meta.get(&key).is_none_or(|record| record.title.is_none()) {
            record_title(meta, &key.id, title, None);
        }
    }
    warnings
}

fn read_dir_sorted(dir: &Path, warnings: &mut Vec<String>, scan: Scan) -> Vec<PathBuf> {
    if scan.cancelled() {
        return Vec::new();
    }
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
        if scan.cancelled() {
            break;
        }
        match entry_result {
            Ok(entry) => paths.push(entry.path()),
            Err(err) => warnings.push(format!(
                "antigravity: failed to read directory entry in {}: {err}",
                dir.display()
            )),
        }
    }
    if scan.cancelled() {
        return Vec::new();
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

fn record_title(meta: &mut Metadata, id: &str, title: String, source: Option<&'static str>) {
    meta.record(
        SessionKey {
            agent: Agent::Antigravity,
            id: id.to_string(),
        },
        SessionMetadata {
            title: Some(title),
            source,
            ..SessionMetadata::default()
        },
    );
}

fn collect_annotations(
    root: &roots::Root,
    meta: &mut Metadata,
    warnings: &mut Vec<String>,
    scan: Scan,
) {
    let dir = root.path.join("annotations");
    if !dir.is_dir() {
        return;
    }
    for path in read_dir_sorted(&dir, warnings, scan) {
        if scan.cancelled() {
            break;
        }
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
            record_title(
                meta,
                sid,
                trimmed.chars().take(TITLE_CHARS).collect(),
                root.source,
            );
        }
    }
}

struct ConversationDb {
    path: PathBuf,
    key: SessionKey,
    blob: Option<Vec<u8>>,
    source: Option<&'static str>,
    prompt: Option<String>,
}

fn collect_conversations(
    roots: &[roots::Root],
    since: Option<Timestamp>,
    meta: &mut Metadata,
    warnings: &mut Vec<String>,
    scan: Scan,
) -> Vec<(SessionKey, String)> {
    let mut prompts = Vec::new();
    let Some(utc_offset) = FixedOffset::east_opt(0) else {
        return prompts;
    };

    // An IDE session can spawn a CLI worker in a different data root.
    let mut paths = Vec::new();
    for root in roots {
        if scan.cancelled() {
            return prompts;
        }
        let dir = root.path.join("conversations");
        if !dir.is_dir() {
            continue;
        }
        let source = root.source;
        paths.extend(
            read_dir_sorted(&dir, warnings, scan)
                .into_iter()
                .map(|path| (path, source)),
        );
    }
    let mut dbs = Vec::new();
    let mut active_keys = Vec::new();
    let mut spawned = HashMap::new();
    for (db, source) in paths {
        if scan.cancelled() {
            return prompts;
        }
        if db.extension().and_then(|e| e.to_str()) != Some("db") {
            continue;
        }
        let Some(sid) = db
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let key = SessionKey {
            agent: Agent::Antigravity,
            id: sid.to_string(),
        };
        let connection = open_conversation(&db, scan);
        let blob = connection.as_ref().and_then(read_trajectory_blob);
        if let Some(launches) = &mut meta.launches
            && let Some((at, folder)) = connection.as_ref().and_then(starts::read)
        {
            launches.start(key.clone(), at, folder);
        }
        let prompt = if meta.get(&key).is_none_or(|record| record.title.is_none()) {
            connection.as_ref().and_then(prompt::title)
        } else {
            None
        };
        if let Some(connection) = connection
            && let Err(err) = workers::collect_links(&connection, sid, &mut spawned, scan)
            && !scan.cancelled()
            // Like the trajectory reader, retain spans for non-SQLite files.
            && err.sqlite_error_code() != Some(rusqlite::ErrorCode::NotADatabase)
        {
            warnings.push(format!(
                "antigravity: failed to read worker links from {}: {err}",
                db.display()
            ));
        }
        if let Some(parent_id) = blob
            .as_deref()
            .and_then(|b| extract_parent_id(b, sid, scan))
        {
            meta.record(
                key.clone(),
                SessionMetadata {
                    parent_id: Some(parent_id),
                    ..SessionMetadata::default()
                },
            );
        }
        if since.is_some() && !stale(&db, since) {
            active_keys.push(key.clone());
        }
        dbs.push(ConversationDb {
            path: db,
            key,
            blob,
            source,
            prompt,
        });
    }

    // A native link is authoritative. Repeated spawn results from different parents
    // are ambiguous, so leave those workers separate.
    for (id, parent_id) in spawned {
        if scan.cancelled() {
            return prompts;
        }
        let key = SessionKey {
            agent: Agent::Antigravity,
            id,
        };
        if parent_id.is_some() && meta.get(&key).is_none_or(|r| r.parent_id.is_none()) {
            meta.record(
                key,
                SessionMetadata {
                    parent_id,
                    ..SessionMetadata::default()
                },
            );
        }
    }

    let active_roots: Option<HashSet<SessionKey>> = since.map(|_| {
        active_keys
            .iter()
            .take_while(|_| !scan.cancelled())
            .map(|k| meta.root_of(k))
            .collect()
    });

    for entry in dbs {
        if scan.cancelled() {
            break;
        }
        if let Some(roots) = &active_roots
            && !roots.contains(&meta.root_of(&entry.key))
        {
            continue;
        }
        if meta.launches.is_some() {
            let owner = meta.root_of(&entry.key);
            if let Some(launches) = &mut meta.launches {
                if owner != entry.key {
                    launches.exclude(&entry.key);
                }
                commands::collect(&entry.path, owner, launches, scan);
            }
        }
        let st = match fs::metadata(&entry.path) {
            Ok(st) => st,
            Err(err) => {
                warnings.push(format!(
                    "antigravity: failed to stat {}: {err}",
                    entry.path.display()
                ));
                continue;
            }
        };
        let mtime = match st.modified() {
            Ok(mtime) => mtime,
            Err(err) => {
                warnings.push(format!(
                    "antigravity: failed to read mtime for {}: {err}",
                    entry.path.display()
                ));
                continue;
            }
        };
        // Clamp to mtime so backdated/preserved mtimes on filesystems that keep
        // original birthtime (e.g. Linux ext4) never yield started > updated.
        let born = st.created().unwrap_or(mtime).min(mtime);
        meta.record(
            entry.key.clone(),
            SessionMetadata {
                source: entry.source,
                started: Some(DateTime::<Utc>::from(born).with_timezone(&utc_offset)),
                updated: Some(DateTime::<Utc>::from(mtime).with_timezone(&utc_offset)),
                ..SessionMetadata::default()
            },
        );
        let has_title = meta
            .get(&entry.key)
            .and_then(|r| r.title.as_ref())
            .is_some();
        if !has_title {
            if let Some(name) = entry
                .blob
                .as_deref()
                .and_then(|blob| extract_swarm_worker(blob, scan))
            {
                record_title(meta, &entry.key.id, format!("Swarm worker: {name}"), None);
            } else if let Some(title) = entry
                .prompt
                .filter(|_| meta.root_of(&entry.key) == entry.key)
            {
                // Existing brain headings take precedence over the prompt.
                prompts.push((entry.key, title));
            } else if entry.source == Some(roots::CLI) {
                record_title(meta, &entry.key.id, CLI_FALLBACK_TITLE.to_string(), None);
            }
        }
    }
    prompts
}

fn open_conversation(db: &Path, scan: Scan) -> Option<Connection> {
    let mut con = Connection::open_with_flags(
        db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    con.busy_timeout(Duration::from_millis(SQLITE_BUSY_TIMEOUT_MS))
        .ok()?;
    // SQLite can scan many nonmatching steps before yielding a single row.
    if let Some(flag) = scan.0 {
        const PROGRESS_OPS: i32 = 1000;
        let flag = flag.clone();
        con.progress_handler(
            PROGRESS_OPS,
            Some(move || flag.load(std::sync::atomic::Ordering::Acquire)),
        )
        .ok()?;
    }
    Some(con)
}

fn read_trajectory_blob(con: &Connection) -> Option<Vec<u8>> {
    let mut stmt = con
        .prepare("SELECT * FROM trajectory_metadata_blob LIMIT 1")
        .ok()?;
    let col_count = stmt.column_count();
    let mut rows = stmt.query([]).ok()?;
    let row = rows.next().ok()??;
    let mut blob = Vec::new();
    for idx in 0..col_count {
        match row.get_ref(idx).ok()? {
            ValueRef::Null => {}
            ValueRef::Blob(bytes) => blob.extend_from_slice(bytes),
            ValueRef::Text(text) => blob.extend_from_slice(text),
            ValueRef::Integer(num) => blob.extend_from_slice(num.to_string().as_bytes()),
            ValueRef::Real(num) => blob.extend_from_slice(num.to_string().as_bytes()),
        }
    }
    Some(blob)
}

fn extract_parent_id(blob: &[u8], self_id: &str, scan: Scan) -> Option<String> {
    const RECORD_LEN: usize = PARENT_TAG.len() + UUID_LEN + ROOT_TAG.len() + UUID_LEN;
    for window in blob.windows(RECORD_LEN) {
        if scan.cancelled() {
            return None;
        }
        if !window.starts_with(PARENT_TAG) {
            continue;
        }
        let parent_start = PARENT_TAG.len();
        let root_tag_start = parent_start + UUID_LEN;
        if !window[root_tag_start..].starts_with(ROOT_TAG) {
            continue;
        }
        let parent = &window[parent_start..root_tag_start];
        let root = &window[root_tag_start + ROOT_TAG.len()..];
        if is_canonical_uuid(parent) && is_canonical_uuid(root) && parent != self_id.as_bytes() {
            return std::str::from_utf8(parent).ok().map(str::to_string);
        }
    }
    None
}

fn extract_swarm_worker<'a>(blob: &'a [u8], scan: Scan) -> Option<&'a str> {
    for (i, &prefix) in blob.iter().enumerate() {
        if scan.cancelled() {
            return None;
        }
        if !matches!(prefix, 0x02..=0x3f) {
            continue;
        }
        let name_start = i + 1;
        if !blob
            .get(name_start)
            .is_some_and(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9'))
        {
            continue;
        }
        let mut end = name_start + 1;
        while end < blob.len()
            && end - name_start < SWARM_MAX_NAME_LEN
            && matches!(blob[end], b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-')
        {
            end += 1;
        }
        if end - name_start < 2 || blob.get(end) != Some(&0x42) {
            continue;
        }
        let after_tag = end + 1;
        if (0..=SWARM_MAX_GAP_BYTES).any(|gap| {
            blob.get(after_tag + gap..after_tag + gap + SWARM_MARKER.len()) == Some(SWARM_MARKER)
        }) {
            return std::str::from_utf8(&blob[name_start..end]).ok();
        }
    }
    None
}

fn collect_brain(root: &roots::Root, meta: &mut Metadata, warnings: &mut Vec<String>, scan: Scan) {
    let brain_dir = root.path.join("brain");
    if !brain_dir.is_dir() {
        return;
    }
    for subdir in read_dir_sorted(&brain_dir, warnings, scan)
        .into_iter()
        .take_while(|_| !scan.cancelled())
        .filter(|p| p.is_dir())
    {
        for path in read_dir_sorted(&subdir, warnings, scan) {
            if scan.cancelled() {
                break;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            // Folders above `brain/` can carry UUIDs of their own, such as a host's slot ID.
            let Ok(brain_path) = path.strip_prefix(&brain_dir) else {
                continue;
            };
            let brain_path = brain_path.to_string_lossy();
            let Some(uuid) = extract_first_uuid(&brain_path) else {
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
                        record_title(meta, uuid, title, root.source);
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

fn is_canonical_uuid(slice: &[u8]) -> bool {
    slice.len() == UUID_LEN
        && slice.iter().enumerate().all(|(i, &b)| {
            if UUID_HYPHENS.contains(&i) {
                b == b'-'
            } else {
                matches!(b, b'0'..=b'9' | b'a'..=b'f')
            }
        })
}

fn extract_first_uuid(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    for slice in bytes.windows(UUID_LEN) {
        if is_canonical_uuid(slice) {
            return std::str::from_utf8(slice).ok();
        }
    }
    None
}
