use std::collections::HashSet;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::thread;

use serde_json::{Map, Value};

use crate::metadata::{Agent, Metadata, SessionKey, SessionMetadata};
use crate::providers::{collect_jsonl_files, stale};
use crate::timestamps::{Timestamp, parse_timestamp};

const ROOTS: &[&str] = &[".claude/projects", ".config/claude/projects"];
const PROMPT_CHARS: usize = 55;
const UNTITLED: &str = "(untitled)";
const MAX_READERS: usize = 8;

struct DiscoveredFile {
    path: PathBuf,
    key: SessionKey,
    is_subagent: bool,
}

#[derive(Default)]
struct SessionScan {
    first: Option<Timestamp>,
    last: Option<Timestamp>,
    custom: Option<String>,
    ai: Option<String>,
    prompt: Option<String>,
}

/// Collect Claude Code session metadata from `~/.claude/projects` and
/// `~/.config/claude/projects`, returning any degraded-metadata warnings.
pub fn collect_claude(home: &Path, since: Option<Timestamp>, meta: &mut Metadata) -> Vec<String> {
    let mut warnings = Vec::new();
    let mut raw_paths = Vec::new();
    for root in ROOTS {
        let base = home.join(root);
        if base.is_dir() {
            collect_jsonl_files("claude", &base, &mut raw_paths, &mut warnings);
        }
    }

    let mut discovered = Vec::with_capacity(raw_paths.len());
    let mut active_keys = Vec::new();
    for path in raw_paths {
        let Some(session_id) = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .filter(|stem| !stem.is_empty())
        else {
            continue;
        };
        let key = SessionKey {
            agent: Agent::Claude,
            id: session_id.to_string(),
        };
        let subagent_idx = subagent_component_index(&path);
        if let Some(idx) = subagent_idx
            && let Some(parent_id) = parent_at(&path, idx)
        {
            meta.record(
                key.clone(),
                SessionMetadata {
                    parent_id: Some(parent_id),
                    ..SessionMetadata::default()
                },
            );
        }
        if !stale(&path, since) {
            active_keys.push(key.clone());
        }
        discovered.push(DiscoveredFile {
            path,
            key,
            is_subagent: subagent_idx.is_some(),
        });
    }

    let active_roots: HashSet<SessionKey> =
        active_keys.iter().map(|key| meta.root_of(key)).collect();
    discovered.retain(|entry| active_roots.contains(&meta.root_of(&entry.key)));
    read_sessions(&discovered, meta, &mut warnings);
    warnings
}

/// Merge scans in discovery order so duplicate IDs retain title precedence.
fn read_sessions(entries: &[DiscoveredFile], meta: &mut Metadata, warnings: &mut Vec<String>) {
    let readers = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MAX_READERS)
        .min(entries.len());
    // File sizes vary widely. Let each reader claim another file as it finishes.
    let mut results = vec![None; entries.len()];
    let remaining = Mutex::new(entries.iter().zip(&mut results));
    let scan = || {
        loop {
            let next = match remaining.lock() {
                Ok(mut queue) => queue.next(),
                Err(_) => return,
            };
            let Some((entry, result)) = next else {
                return;
            };
            let mut notices = Vec::new();
            let record = read_session(entry, &mut notices);
            *result = Some((record, notices));
        }
    };
    thread::scope(|scope| {
        let mut workers = Vec::new();
        for _ in 1..readers {
            match thread::Builder::new().spawn_scoped(scope, scan) {
                Ok(worker) => workers.push(worker),
                // The caller drains the same queue even if the OS limits threads.
                Err(_) => break,
            }
        }
        scan();
        for worker in workers {
            if worker.join().is_err() {
                warnings.push("claude: reader failed, retrying unfinished files".into());
            }
        }
    });
    for (entry, result) in entries.iter().zip(results) {
        let record = match result {
            Some((record, notices)) => {
                warnings.extend(notices);
                record
            }
            None => read_session(entry, warnings),
        };
        if let Some(record) = record {
            meta.record(entry.key.clone(), record);
        }
    }
}

fn subagent_component_index(path: &Path) -> Option<usize> {
    path.components().position(|component| {
        matches!(component, Component::Normal(name) if name.to_str() == Some("subagents"))
    })
}

fn parent_at(path: &Path, subagent_idx: usize) -> Option<String> {
    if subagent_idx == 0 {
        return None;
    }
    match path.components().nth(subagent_idx - 1) {
        Some(Component::Normal(parent)) => parent
            .to_str()
            .filter(|text| !text.is_empty())
            .map(str::to_string),
        _ => None,
    }
}

fn read_session(entry: &DiscoveredFile, warnings: &mut Vec<String>) -> Option<SessionMetadata> {
    let path = &entry.path;
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) => {
            warnings.push(format!("claude: failed to open {}: {err}", path.display()));
            return None;
        }
    };
    let mut reader = BufReader::new(file);
    let mut buf = Vec::new();
    let mut scan = SessionScan::default();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) => break,
            Ok(_) => {
                let line = String::from_utf8_lossy(&buf);
                scan_line(&line, &mut scan);
            }
            Err(err) => {
                warnings.push(format!("claude: failed to read {}: {err}", path.display()));
                break;
            }
        }
    }

    let title = if entry.is_subagent {
        None
    } else {
        Some(
            scan.custom
                .or(scan.ai)
                .or(scan.prompt)
                .unwrap_or_else(|| UNTITLED.to_string()),
        )
    };
    Some(SessionMetadata {
        title,
        started: scan.first,
        updated: scan.last,
        parent_id: None,
    })
}

fn scan_line(line: &str, scan: &mut SessionScan) {
    let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(line) else {
        return;
    };
    if let Some(ts) = extract_timestamp(&obj) {
        scan.first = Some(scan.first.map_or(ts, |prev| prev.min(ts)));
        scan.last = Some(scan.last.map_or(ts, |prev| prev.max(ts)));
    }
    match obj.get("type").and_then(Value::as_str) {
        Some("custom-title") => {
            if let Some(title) =
                non_empty_str(obj.get("customTitle")).or_else(|| non_empty_str(obj.get("title")))
            {
                scan.custom = Some(title.to_string());
            }
        }
        Some("ai-title") => {
            if let Some(title) =
                non_empty_str(obj.get("aiTitle")).or_else(|| non_empty_str(obj.get("title")))
            {
                scan.ai = Some(title.to_string());
            }
        }
        Some("user") if scan.prompt.is_none() => {
            if let Some(content) = obj
                .get("message")
                .and_then(Value::as_object)
                .and_then(|msg| msg.get("content"))
                .and_then(Value::as_str)
                && !content.is_empty()
                && !content.starts_with('<')
            {
                let truncated: String = content.chars().take(PROMPT_CHARS).collect();
                scan.prompt = Some(truncated.replace('\n', " "));
            }
        }
        _ => {}
    }
}

fn extract_timestamp(obj: &Map<String, Value>) -> Option<Timestamp> {
    non_empty_str(obj.get("timestamp"))
        .or_else(|| {
            obj.get("snapshot")
                .and_then(Value::as_object)
                .and_then(|snap| non_empty_str(snap.get("timestamp")))
        })
        .and_then(parse_timestamp)
}

fn non_empty_str(value: Option<&Value>) -> Option<&str> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}
