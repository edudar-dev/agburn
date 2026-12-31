mod commands;

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::BufReader;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::thread;

use serde_json::{Map, Value};

use crate::metadata::{Agent, Metadata, SessionKey, SessionMetadata};
use crate::providers::Scan;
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
    commands: Option<commands::Commands>,
    start: Option<(Timestamp, PathBuf)>,
    entrypoint_seen: bool,
    excluded: bool,
    first: Option<Timestamp>,
    last: Option<Timestamp>,
    custom: Option<String>,
    ai: Option<String>,
    prompt: Option<String>,
}

/// Collect Claude Code session metadata from `~/.claude/projects` and
/// `~/.config/claude/projects`, returning any degraded-metadata warnings.
pub fn collect_claude(home: &Path, since: Option<Timestamp>, meta: &mut Metadata) -> Vec<String> {
    scan_claude(home, since, meta, Scan::default())
}

/// Stop collecting when the refresh is cancelled.
pub fn scan_claude(
    home: &Path,
    since: Option<Timestamp>,
    meta: &mut Metadata,
    scan: Scan,
) -> Vec<String> {
    let mut warnings = Vec::new();
    let mut raw_paths = Vec::new();
    for root in ROOTS {
        if scan.cancelled() {
            return warnings;
        }
        let base = home.join(root);
        if base.is_dir() {
            collect_jsonl_files("claude", &base, &mut raw_paths, &mut warnings, scan);
        }
    }

    let mut discovered = Vec::with_capacity(raw_paths.len());
    let mut active_keys = Vec::new();
    for path in raw_paths {
        if scan.cancelled() {
            return warnings;
        }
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

    if scan.cancelled() {
        return warnings;
    }
    let active_roots: HashSet<SessionKey> = active_keys
        .iter()
        .take_while(|_| !scan.cancelled())
        .map(|key| meta.root_of(key))
        .collect();
    discovered
        .retain(|entry| !scan.cancelled() && active_roots.contains(&meta.root_of(&entry.key)));
    if !scan.cancelled() {
        read_sessions(&discovered, meta, &mut warnings, scan);
    }
    warnings
}

/// Merge scans in discovery order so duplicate IDs retain title precedence.
fn read_sessions(
    entries: &[DiscoveredFile],
    meta: &mut Metadata,
    warnings: &mut Vec<String>,
    scan: Scan,
) {
    let readers = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MAX_READERS)
        .min(entries.len());
    // File sizes vary widely. Let each reader claim another file as it finishes.
    let mut results: Vec<_> = (0..entries.len()).map(|_| None).collect();
    let remaining = Mutex::new(entries.iter().zip(&mut results));
    let track = meta.launches.is_some();
    let read_next = || {
        while !scan.cancelled() {
            let next = match remaining.lock() {
                Ok(mut queue) => queue.next(),
                Err(_) => return,
            };
            let Some((entry, result)) = next else {
                return;
            };
            let mut notices = Vec::new();
            let record = read_session(entry, &mut notices, scan, track);
            *result = Some((record, notices));
        }
    };
    thread::scope(|scope| {
        let mut workers = Vec::new();
        for _ in 1..readers {
            match thread::Builder::new().spawn_scoped(scope, read_next) {
                Ok(worker) => workers.push(worker),
                // The caller drains the same queue even if the OS limits threads.
                Err(_) => break,
            }
        }
        read_next();
        for worker in workers {
            if worker.join().is_err() {
                warnings.push("claude: reader failed, retrying unfinished files".into());
            }
        }
    });
    let mut commands = HashMap::<SessionKey, commands::Commands>::new();
    let mut excluded = HashSet::new();
    for (entry, result) in entries.iter().zip(results) {
        if scan.cancelled() {
            return;
        }
        let record = match result {
            Some((record, notices)) => {
                warnings.extend(notices);
                record
            }
            None => read_session(entry, warnings, scan, track),
        };
        if let Some(record) = record {
            if !entry.is_subagent && record.excluded {
                excluded.insert(entry.key.clone());
            }
            if !entry.is_subagent
                && let Some((at, folder)) = record.start
                && let Some(launches) = &mut meta.launches
            {
                launches.start(entry.key.clone(), at, folder);
                launches.require_invocation(entry.key.clone(), invokes_cli);
            }
            if let Some(calls) = record.commands {
                commands
                    .entry(meta.root_of(&entry.key))
                    .or_default()
                    .merge(calls);
            }
            meta.record(
                entry.key.clone(),
                SessionMetadata {
                    title: (!entry.is_subagent).then(|| {
                        record
                            .custom
                            .or(record.ai)
                            .or(record.prompt)
                            .unwrap_or_else(|| UNTITLED.to_string())
                    }),
                    started: record.first,
                    updated: record.last,
                    parent_id: None,
                },
            );
        }
    }
    if let Some(launches) = &mut meta.launches {
        for key in excluded {
            launches.exclude(&key);
        }
        for (root, calls) in commands {
            calls.finish(root, launches, scan);
        }
    }
}

fn invokes_cli(text: &str) -> bool {
    // Codex quotes individual argv elements, while Claude records shell text.
    let mut args = text
        .split_whitespace()
        .map(|arg| arg.trim_matches(['\'', '"']));
    let Some(program) = args.next() else {
        return false;
    };
    matches!(
        program.rsplit(['/', '\\']).next(),
        Some("claude" | "claude.exe")
    ) && args.any(|arg| matches!(arg, "-p" | "--print"))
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

fn read_session(
    entry: &DiscoveredFile,
    warnings: &mut Vec<String>,
    scan: Scan,
    track: bool,
) -> Option<SessionScan> {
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
    let mut session = SessionScan {
        commands: track.then(commands::Commands::default),
        ..SessionScan::default()
    };
    loop {
        buf.clear();
        match scan.read_line(&mut reader, &mut buf) {
            Ok(0) => break,
            Ok(_) => {
                let line = String::from_utf8_lossy(&buf);
                scan_line(&entry.key, &line, &mut session);
            }
            Err(err) => {
                warnings.push(format!("claude: failed to read {}: {err}", path.display()));
                break;
            }
        }
    }

    Some(session)
}

fn scan_line(key: &SessionKey, line: &str, scan: &mut SessionScan) {
    let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(line) else {
        return;
    };
    if scan.commands.is_some()
        && let Some(entry) = obj.get("entrypoint")
    {
        if entry != "cli" {
            scan.excluded = true;
            scan.start = None;
        } else if !scan.entrypoint_seen
            && obj.get("parentUuid") == Some(&Value::Null)
            && obj.get("isSidechain") != Some(&Value::Bool(true))
            && obj.get("sessionId").is_none_or(|id| id == &key.id)
            && let Some(at) = non_empty_str(obj.get("timestamp")).and_then(parse_timestamp)
            && let Some(folder) = non_empty_str(obj.get("cwd"))
        {
            scan.start = Some((at, folder.into()));
        }
        scan.entrypoint_seen = true;
    }
    if let Some(ts) = extract_timestamp(&obj) {
        if let Some(commands) = &mut scan.commands {
            commands.record(key, &obj, ts);
        }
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
