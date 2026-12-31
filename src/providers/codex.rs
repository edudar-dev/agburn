use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::launch::{Command, Launches};

use serde_json::{Map, Value};

use crate::metadata::{Agent, Metadata, SessionKey, SessionMetadata};
use crate::providers::Scan;
use crate::providers::{collect_files, stale};
use crate::timestamps::{Timestamp, parse_timestamp};

const TAIL_CHUNK_BYTES: u64 = 4096;
/// Codex CLI moves archived rollouts out of `sessions`; ccusage prices both folders.
const ROLLOUT_DIRS: [&str; 2] = [".codex/sessions", ".codex/archived_sessions"];

struct SessionHeader {
    key: SessionKey,
    parent_id: Option<String>,
    start: Option<Timestamp>,
    exec_folder: Option<PathBuf>,
}

/// Collect Codex CLI session metadata from `~/.codex/session_index.jsonl` and
/// `~/.codex/{sessions,archived_sessions}/**/*.jsonl{,.zst}`, returning any
/// degraded-metadata warnings.
pub fn collect_codex(home: &Path, since: Option<Timestamp>, meta: &mut Metadata) -> Vec<String> {
    scan_codex(home, since, meta, Scan::default())
}

/// Stop collecting when the refresh is cancelled.
pub fn scan_codex(
    home: &Path,
    since: Option<Timestamp>,
    meta: &mut Metadata,
    scan: Scan,
) -> Vec<String> {
    let mut warnings = Vec::new();
    if scan.cancelled() {
        return warnings;
    }
    let index = home.join(".codex/session_index.jsonl");
    match fs::metadata(&index) {
        Ok(stat) if stat.is_dir() => {}
        Ok(_) => read_index(&index, meta, &mut warnings, scan),
        Err(err) if err.kind() == ErrorKind::NotFound => {
            if fs::symlink_metadata(&index).is_ok() {
                warnings.push(format!("codex: failed to open {}: {err}", index.display()));
            }
        }
        Err(err) => warnings.push(format!(
            "codex: failed to inspect {}: {err}",
            index.display()
        )),
    }

    let mut paths = Vec::new();
    for dir in ROLLOUT_DIRS {
        if scan.cancelled() {
            return warnings;
        }
        let dir = home.join(dir);
        if dir.is_dir() {
            collect_files("codex", &dir, &is_rollout, &mut paths, &mut warnings, scan);
        }
    }

    let mut headers = Vec::with_capacity(paths.len());
    let mut active_keys = Vec::new();
    for path in paths {
        if scan.cancelled() {
            return warnings;
        }
        let Some(header) = read_header(&path, &mut warnings, scan) else {
            continue;
        };
        if let Some(parent_id) = header.parent_id {
            let record = SessionMetadata {
                parent_id: Some(parent_id),
                ..Default::default()
            };
            meta.record(header.key.clone(), record);
        }
        if !stale(&path, since) {
            active_keys.push(header.key.clone());
        }
        headers.push((path, header.key, header.start, header.exec_folder));
    }

    let active_roots: HashSet<SessionKey> = active_keys
        .iter()
        .take_while(|_| !scan.cancelled())
        .map(|k| meta.root_of(k))
        .collect();
    for (path, key, start, folder) in headers {
        if scan.cancelled() {
            return warnings;
        }
        let root = meta.root_of(&key);
        if active_roots.contains(&root) {
            if let Some(launches) = &mut meta.launches
                && let (Some(at), Some(folder)) = (start, folder)
                && root == key
            {
                launches.start(key.clone(), at, folder);
            }
            let last_activity = if is_compressed(&path) {
                read_compressed_tail_timestamp(
                    &path,
                    &root,
                    meta.launches.as_mut(),
                    &mut warnings,
                    scan,
                )
            } else {
                if let Some(launches) = &mut meta.launches {
                    read_commands(&path, &root, launches, &mut warnings, scan);
                }
                read_tail_timestamp(&path, &mut warnings, scan)
            };
            let end = last_activity.or(start);
            let record = SessionMetadata {
                started: start,
                updated: end,
                ..Default::default()
            };
            meta.record(key, record);
        }
    }
    warnings
}

/// Codex CLI compresses older rollouts to `*.jsonl.zst`.
fn is_rollout(path: &Path) -> bool {
    let is_jsonl = |path: &Path| path.extension().is_some_and(|ext| ext == "jsonl");
    is_jsonl(path)
        || (is_compressed(path) && path.file_stem().is_some_and(|s| is_jsonl(s.as_ref())))
}

fn is_compressed(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "zst")
}

fn open_rollout(path: &Path) -> io::Result<Box<dyn BufRead>> {
    let file = File::open(path)?;
    Ok(if is_compressed(path) {
        Box::new(BufReader::new(zstd::Decoder::new(file)?))
    } else {
        Box::new(BufReader::new(file))
    })
}

fn read_index(path: &Path, meta: &mut Metadata, warnings: &mut Vec<String>, scan: Scan) {
    let Ok(file) = File::open(path)
        .map_err(|e| warnings.push(format!("codex: failed to open {}: {e}", path.display())))
    else {
        return;
    };
    let mut reader = BufReader::new(file);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match scan.read_line(&mut reader, &mut buf) {
            Ok(0) => break,
            Ok(_) => {
                let line = String::from_utf8_lossy(&buf);
                let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                let Some(id) = non_blank_str(obj.get("id")) else {
                    continue;
                };
                let Some(title) = obj.get("thread_name").and_then(Value::as_str) else {
                    continue;
                };
                let key = SessionKey {
                    agent: Agent::Codex,
                    id: id.to_string(),
                };
                let record = SessionMetadata {
                    title: Some(title.to_string()),
                    ..Default::default()
                };
                meta.record(key, record);
            }
            Err(err) => {
                warnings.push(format!("codex: failed to read {}: {err}", path.display()));
                break;
            }
        }
    }
}

fn read_header(path: &Path, warnings: &mut Vec<String>, scan: Scan) -> Option<SessionHeader> {
    let mut reader = open_rollout(path)
        .map_err(|e| warnings.push(format!("codex: failed to open {}: {e}", path.display())))
        .ok()?;
    let mut buf = Vec::new();
    match scan.read_line(&mut reader, &mut buf) {
        Ok(0) => return None,
        Ok(_) => {}
        Err(err) => {
            warnings.push(format!("codex: failed to read {}: {err}", path.display()));
            return None;
        }
    }
    let Ok(Value::Object(head)) = serde_json::from_str::<Value>(&String::from_utf8_lossy(&buf))
    else {
        return None;
    };
    let payload = head.get("payload").and_then(Value::as_object)?;
    let id = non_blank_str(payload.get("id"))?;
    let start = non_blank_str(payload.get("timestamp"))
        .and_then(parse_timestamp)
        .or_else(|| non_blank_str(head.get("timestamp")).and_then(parse_timestamp));
    Some(SessionHeader {
        key: SessionKey {
            agent: Agent::Codex,
            id: id.to_string(),
        },
        parent_id: extract_parent_id(payload),
        exec_folder: (head.get("type").and_then(Value::as_str) == Some("session_meta")
            && payload.get("source").and_then(Value::as_str) == Some("exec"))
        .then(|| folder(payload.get("cwd")?))
        .flatten(),
        start,
    })
}

fn folder(value: &Value) -> Option<PathBuf> {
    let cwd = value.as_str()?;
    if cwd.starts_with("file:") {
        return super::file_uri(cwd.as_bytes());
    }
    (!cwd.contains('\0')).then(|| cwd.into())
}

/// Collect completed shell commands for the rollout's top-level session.
fn read_commands(
    path: &Path,
    root: &SessionKey,
    launches: &mut Launches,
    warnings: &mut Vec<String>,
    scan: Scan,
) {
    let result = File::open(path).and_then(|file| {
        let mut reader = BufReader::new(file);
        let mut line = Vec::new();
        while scan.read_line(&mut reader, &mut line)? != 0 {
            record_command(&line, root, launches);
            line.clear();
        }
        Ok(())
    });
    if let Err(err) = result {
        warnings.push(format!("codex: failed to read {}: {err}", path.display()));
    }
}

fn record_command(line: &[u8], root: &SessionKey, launches: &mut Launches) {
    // Most lines contain no commands. Avoid decoding encrypted records and large outputs.
    let Ok(text) = std::str::from_utf8(line) else {
        return;
    };
    if !text.contains("CommandExecution") {
        return;
    }
    let Ok(event) = serde_json::from_str::<Value>(text) else {
        return;
    };
    if let Some(command) = completed_command(&event, root) {
        launches.command(command);
    }
}

fn completed_command(event: &Value, root: &SessionKey) -> Option<Command> {
    let payload = &event["payload"];
    let item = &payload["item"];
    if event["type"] != "event_msg"
        || payload["type"] != "item_completed"
        || item["type"] != "CommandExecution"
        || !matches!(item["status"].as_str(), Some("completed" | "failed"))
    {
        return None;
    }
    let ended = parse_timestamp(event["timestamp"].as_str()?)?;
    let duration = &item["duration"];
    let seconds = i64::try_from(duration["secs"].as_u64()?).ok()?;
    const NANOS_PER_SECOND: i64 = 1_000_000_000;
    let nanos = i64::try_from(duration["nanos"].as_u64()?).ok()?;
    if nanos >= NANOS_PER_SECOND {
        return None;
    }
    let elapsed = chrono::Duration::try_seconds(seconds)?
        .checked_add(&chrono::Duration::nanoseconds(nanos))?;
    let argv = item["command"]
        .as_array()?
        .iter()
        .map(Value::as_str)
        .collect::<Option<Vec<_>>>()?;
    let text = command_text(&argv)?;
    Some(Command {
        owner: root.clone(),
        started: ended.checked_sub_signed(elapsed)?,
        ended: Some(ended),
        folder: folder(&item["cwd"])?,
        text,
    })
}

/// Preserve literal argument boundaries unless a shell interprets a script.
fn command_text(argv: &[&str]) -> Option<String> {
    if argv.first()?.trim().is_empty() {
        return None;
    }
    let executable = argv
        .first()?
        .rsplit(['/', '\\'])
        .next()?
        .to_ascii_lowercase();
    let program = executable.strip_suffix(".exe").unwrap_or(&executable);
    // A script operand ends shell options. Its own -c may be ordinary input.
    let mut options = argv[1..].windows(2).take_while(|pair| {
        pair[0].starts_with('-')
            && !matches!(pair[0], "-" | "--")
            && !pair[0].eq_ignore_ascii_case("-file")
    });
    let script = match program {
        "bash" | "sh" | "zsh" | "fish" | "dash" | "ksh" => {
            options.find(|pair| matches!(pair[0], "-c" | "-lc" | "-ic" | "-cl"))
        }
        "powershell" | "pwsh" => options.find(|pair| {
            pair[0].eq_ignore_ascii_case("-command") || pair[0].eq_ignore_ascii_case("-c")
        }),
        _ => None,
    };
    if let Some(pair) = script {
        return Some(pair[1].to_string());
    }
    // Keep whitespace in an argument from creating a spurious path match.
    Some(
        argv.iter()
            .map(|arg| format!("'{}'", arg.replace('\'', "'\\''")))
            .collect::<Vec<_>>()
            .join(" "),
    )
}

fn extract_parent_id(payload: &Map<String, Value>) -> Option<String> {
    non_blank_str(payload.get("parent_thread_id"))
        .or_else(|| non_blank_str(payload.get("parent_session_id")))
        .or_else(|| {
            payload
                .get("source")
                .and_then(Value::as_object)
                .and_then(|s| s.get("subagent"))
                .and_then(Value::as_object)
                .and_then(|sa| sa.get("thread_spawn"))
                .and_then(Value::as_object)
                .and_then(|ts| non_blank_str(ts.get("parent_thread_id")))
        })
        .map(str::to_string)
}

fn read_tail_timestamp(path: &Path, warnings: &mut Vec<String>, scan: Scan) -> Option<Timestamp> {
    let mut file = File::open(path)
        .map_err(|e| warnings.push(format!("codex: failed to open {}: {e}", path.display())))
        .ok()?;
    let mut pos = file
        .seek(SeekFrom::End(0))
        .map_err(|e| warnings.push(format!("codex: failed to seek {}: {e}", path.display())))
        .ok()?;
    let mut carry = Vec::new();
    while pos > 0 && !scan.cancelled() {
        let read_start = pos.saturating_sub(TAIL_CHUNK_BYTES);
        let mut buf = vec![0u8; (pos - read_start) as usize];
        if let Err(err) = file
            .seek(SeekFrom::Start(read_start))
            .and_then(|_| file.read_exact(&mut buf))
        {
            warnings.push(format!("codex: failed to read {}: {err}", path.display()));
            return None;
        }
        buf.extend_from_slice(&carry);
        if read_start == 0 {
            return scan_lines_rev(&buf, scan);
        }
        if let Some(first_nl) = buf.iter().position(|&b| b == b'\n') {
            if let Some(ts) = scan_lines_rev(&buf[first_nl + 1..], scan) {
                return Some(ts);
            }
            carry = buf[..first_nl].to_vec();
        } else {
            carry = buf;
        }
        pos = read_start;
    }
    None
}

/// Zstandard streams cannot be read backwards, so the whole rollout is decompressed.
/// A damaged file still yields the newest timestamp before the damage.
fn read_compressed_tail_timestamp(
    path: &Path,
    root: &SessionKey,
    launches: Option<&mut Launches>,
    warnings: &mut Vec<String>,
    scan: Scan,
) -> Option<Timestamp> {
    let mut reader = open_rollout(path)
        .map_err(|e| warnings.push(format!("codex: failed to open {}: {e}", path.display())))
        .ok()?;
    let mut contents = Vec::new();
    let result = scan.read_all(&mut reader, &mut contents);
    if let Err(err) = result {
        warnings.push(format!("codex: failed to read {}: {err}", path.display()));
    }
    if let Some(launches) = launches {
        for line in contents.split(|byte| *byte == b'\n') {
            if scan.cancelled() {
                return None;
            }
            record_command(line, root, launches);
        }
    }
    scan_lines_rev(&contents, scan)
}

fn scan_lines_rev(slice: &[u8], scan: Scan) -> Option<Timestamp> {
    for line_bytes in slice.rsplit(|&b| b == b'\n') {
        if scan.cancelled() {
            return None;
        }
        if line_bytes.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let Ok(Value::Object(obj)) =
            serde_json::from_str::<Value>(&String::from_utf8_lossy(line_bytes))
        else {
            continue;
        };
        if let Some(ts) = extract_tail_timestamp(&obj) {
            return Some(ts);
        }
    }
    None
}

fn extract_tail_timestamp(obj: &Map<String, Value>) -> Option<Timestamp> {
    non_blank_str(obj.get("timestamp"))
        .and_then(parse_timestamp)
        .or_else(|| {
            obj.get("payload")
                .and_then(Value::as_object)
                .and_then(|p| non_blank_str(p.get("timestamp")))
                .and_then(parse_timestamp)
        })
}

fn non_blank_str(value: Option<&Value>) -> Option<&str> {
    value
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
}
