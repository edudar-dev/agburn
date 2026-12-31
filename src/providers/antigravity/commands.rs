use super::{Connection, File, Path, Scan, SessionKey, open_conversation, starts::field};
use crate::launch::{Command, Launches};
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
            launches.command(command);
        }
    }
}

fn completed(
    db: &Connection,
    owner: &SessionKey,
    planner: i64,
    calls: &Value,
    row: &Value,
) -> Option<Command> {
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
    // An unrelated shell command can overlap a user opening a CLI in the same
    // repository. Require evidence of an agent invocation before considering it.
    if !text
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .any(|word| matches!(word, "agy" | "codex" | "claude"))
    {
        return None;
    }
    let mut lines = row["content"].as_str()?.lines();
    let started = DateTime::parse_from_rfc3339(lines.next()?.strip_prefix("Created At: ")?).ok()?;
    let ended = DateTime::parse_from_rfc3339(lines.next()?.strip_prefix("Completed At: ")?).ok()?;
    if ended < started || DateTime::parse_from_rfc3339(row["created_at"].as_str()?).ok()? != started
    {
        return None;
    }
    let folder = folder(db, index, &text)?;
    Some(Command {
        owner: owner.clone(),
        started,
        ended: Some(ended),
        folder: folder.into(),
        text,
    })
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
