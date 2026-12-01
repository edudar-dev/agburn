use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Component, Path, PathBuf};

use serde_json::{Map, Value};

use crate::metadata::{Agent, Metadata, SessionKey, SessionMetadata};
use crate::providers::stale;
use crate::timestamps::{Timestamp, parse_timestamp};

const ROOTS: &[&str] = &[".claude/projects", ".config/claude/projects"];
const PROMPT_CHARS: usize = 55;
const UNTITLED: &str = "(untitled)";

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
            collect_jsonl_files(&base, &mut raw_paths, &mut warnings);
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
    for entry in discovered {
        if active_roots.contains(&meta.root_of(&entry.key)) {
            read_session(
                &entry.path,
                &entry.key,
                entry.is_subagent,
                meta,
                &mut warnings,
            );
        }
    }
    warnings
}

fn collect_jsonl_files(dir: &Path, paths: &mut Vec<PathBuf>, warnings: &mut Vec<String>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) => {
            warnings.push(format!(
                "claude: failed to read directory {}: {err}",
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
                    "claude: failed to read directory entry in {}: {err}",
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
                    "claude: failed to inspect {}: {err}",
                    path.display()
                ));
                continue;
            }
        };
        if file_type.is_dir() {
            collect_jsonl_files(&path, paths, warnings);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("jsonl") {
            paths.push(path);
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

fn read_session(
    path: &Path,
    key: &SessionKey,
    is_subagent: bool,
    meta: &mut Metadata,
    warnings: &mut Vec<String>,
) {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) => {
            warnings.push(format!("claude: failed to open {}: {err}", path.display()));
            return;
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

    let title = if is_subagent {
        None
    } else {
        Some(
            scan.custom
                .or(scan.ai)
                .or(scan.prompt)
                .unwrap_or_else(|| UNTITLED.to_string()),
        )
    };
    meta.record(
        key.clone(),
        SessionMetadata {
            title,
            started: scan.first,
            updated: scan.last,
            parent_id: None,
        },
    );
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
