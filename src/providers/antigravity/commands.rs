use super::{Connection, File, Path, Scan, SessionKey, open_conversation, starts::field};
use crate::launch::{Command, Launches};
use crate::metadata::Agent;
use chrono::DateTime;
use serde_json::Value;
use std::io::BufReader;

/// The transcript supplies execution times. The corresponding SQLite step
/// supplies the actual working directory, which can differ from the workspace.
pub(super) fn collect(db: &Path, owner: SessionKey, launches: &mut Launches, scan: Scan) {
    let Some(root) = db.parent().and_then(Path::parent) else {
        return;
    };
    let Some(id) = db.file_stem().and_then(|s| s.to_str()) else {
        return;
    };
    if !super::is_canonical_uuid(id.as_bytes()) {
        return;
    }
    let path = root
        .join("brain")
        .join(id)
        .join(".system_generated/logs/transcript.jsonl");
    let Ok(file) = File::open(path) else { return };
    let Some(con) = open_conversation(db, scan) else {
        return;
    };
    let mut reader = BufReader::new(file);
    let mut line = Vec::new();
    let mut pending = None;
    while !scan.cancelled() {
        line.clear();
        match scan.read_line(&mut reader, &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if !line
            .windows(b"tool_calls".len())
            .any(|v| v == b"tool_calls")
            && !line.windows(b"exit_code".len()).any(|v| v == b"exit_code")
        {
            continue;
        }
        let Ok(row) = serde_json::from_slice::<Value>(&line) else {
            pending = None;
            continue;
        };
        if row["source"] != "MODEL" || row["status"] != "DONE" {
            pending = None;
            continue;
        }
        if row["type"] == "PLANNER_RESPONSE" {
            pending = row["step_index"]
                .as_i64()
                .zip(row.get("tool_calls").cloned());
        } else if let Some((index, calls)) = &pending
            && let Some(command) = completed(&con, &owner, *index, calls, &row)
        {
            launches.command_for(command.0, command.1);
        }
    }
}

/// Identify a supported launch form before matching it to a session start.
fn target(text: &str) -> Option<Agent> {
    let text = text.trim();
    let text = text.strip_prefix("set -o pipefail && ").unwrap_or(text);
    let mut args = super::super::invocation_args(text);
    let mut program = args.next()?;
    if program == "quiet-run" && args.next()? == "--timeout" {
        args.next()?.parse::<u64>().ok()?;
        program = args.next()?;
    }
    match program.rsplit(['/', '\\']).next()? {
        "agy" if args.any(|arg| matches!(arg, "-p" | "--prompt" | "acp")) => {
            Some(Agent::Antigravity)
        }
        "run-agy-subagent" if args.any(|arg| matches!(arg, "--prompt" | "--prompt-file")) => {
            Some(Agent::Antigravity)
        }
        "codex" if args.next() == Some("exec") => Some(Agent::Codex),
        "claude" if args.any(|arg| matches!(arg, "-p" | "--print")) => Some(Agent::Claude),
        // ACP clients can launch the CLI from an inline Node script.
        "node"
            if args.next() == Some("-e")
                && (text.contains(r#"spawn("agy", ["acp""#)
                    || text.contains("spawn('agy', ['acp'")) =>
        {
            Some(Agent::Antigravity)
        }
        _ => None,
    }
}

fn completed(
    db: &Connection,
    owner: &SessionKey,
    planner: i64,
    calls: &Value,
    row: &Value,
) -> Option<(Command, Agent)> {
    if row["type"] != "GENERIC" || !row["exit_code"].is_i64() {
        return None;
    }
    let index = row["step_index"].as_i64()?;
    let position = usize::try_from(index.checked_sub(planner)?.checked_sub(1)?).ok()?;
    let call = calls.as_array()?.get(position)?;
    if call["name"] != "run_command" {
        return None;
    }
    // CommandLine is a JSON string encoded inside the transcript argument.
    let text: String = serde_json::from_str(call["args"]["CommandLine"].as_str()?).ok()?;
    let target = target(&text)?;
    let mut lines = row["content"].as_str()?.lines();
    let started = DateTime::parse_from_rfc3339(lines.next()?.strip_prefix("Created At: ")?).ok()?;
    let ended = DateTime::parse_from_rfc3339(lines.next()?.strip_prefix("Completed At: ")?).ok()?;
    if ended < started || DateTime::parse_from_rfc3339(row["created_at"].as_str()?).ok()? != started
    {
        return None;
    }
    let folder = folder(db, index, &text)?;
    Some((
        Command {
            owner: owner.clone(),
            started,
            ended: Some(ended),
            folder: folder.into(),
            text,
        },
        target,
    ))
}

fn folder(db: &Connection, index: i64, command: &str) -> Option<String> {
    let payload: Vec<u8> = db
        .query_row(
            "SELECT step_payload FROM steps WHERE idx = ?1 AND step_type = 132 AND status = 3",
            [index],
            |row| row.get(0),
        )
        .ok()?;
    // Step 132 > tool result > command execution > shell arguments.
    let mut bytes = payload.as_slice();
    for tag in [140, 2, 6, 2] {
        bytes = value(bytes, tag)?;
    }
    if value(bytes, 6)? != command.as_bytes() {
        return None;
    }
    String::from_utf8(value(bytes, 7)?.to_vec()).ok()
}

fn value(mut bytes: &[u8], tag: u64) -> Option<&[u8]> {
    let mut found = None;
    while !bytes.is_empty() {
        let (key, data) = field(&mut bytes)?;
        if key == tag {
            if found.is_some() {
                return None;
            }
            found = data;
        }
    }
    found
}
