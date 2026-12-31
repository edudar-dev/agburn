use std::collections::HashMap;

use rusqlite::{Connection, types::ValueRef};
use serde_json::{Deserializer, Value};

use super::{Scan, is_canonical_uuid};

// Antigravity stores MCP calls as step 132. The payload embeds separate JSON
// objects for the request and the result inside a binary envelope.
const MCP_STEP: i64 = 132;
const SPAWN: &[u8] = b"\"ToolName\":\"spawn_worker\"";

/// Collect explicit spawn links, marking a worker claimed by multiple callers as ambiguous.
pub(super) fn collect_links(
    connection: &Connection,
    caller: &str,
    links: &mut HashMap<String, Option<String>>,
    scan: Scan,
) -> rusqlite::Result<()> {
    let has_steps: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='steps')",
        [],
        |row| row.get(0),
    )?;
    if !has_steps {
        return Ok(());
    }
    let mut query = connection.prepare(
        "SELECT step_payload FROM steps WHERE step_type = ?1 AND instr(step_payload, ?2) > 0",
    )?;
    let mut rows = query.query((MCP_STEP, SPAWN))?;
    while !scan.cancelled() {
        let Some(row) = rows.next()? else {
            break;
        };
        let payload = match row.get_ref(0)? {
            ValueRef::Blob(bytes) | ValueRef::Text(bytes) => bytes,
            // A malformed step must not hide subsequent spawn results.
            _ => continue,
        };
        let Some(id) = spawned_session(payload).filter(|id| id != caller) else {
            continue;
        };
        links
            .entry(id)
            .and_modify(|parent| {
                if parent.as_deref() != Some(caller) {
                    *parent = None;
                }
            })
            .or_insert_with(|| Some(caller.to_owned()));
    }
    Ok(())
}

fn spawned_session(payload: &[u8]) -> Option<String> {
    let (request, rest) = embedded_json(payload, &[br#"{"Arguments":"#])?;
    if !matches!(
        request["ServerName"].as_str(),
        Some("telra_workers" | "tether_workers")
    ) || request["ToolName"] != "spawn_worker"
    {
        return None;
    }
    // MCP results can carry metadata before the content field.
    let (response, _) = embedded_json(rest, &[br#"{"content":"#, br#"{"_meta":"#])?;
    let result = &response["structuredContent"];
    let worker_id = result["worker_id"].as_str().filter(|id| !id.is_empty())?;
    // The response lists other workers in the same conversation too.
    let worker = result["workers"]
        .as_array()?
        .iter()
        .find(|w| w["worker_id"] == worker_id)?;
    let session = worker["session_id"].as_str()?;
    is_canonical_uuid(session.as_bytes()).then(|| session.to_owned())
}

fn embedded_json<'a>(payload: &'a [u8], prefixes: &[&[u8]]) -> Option<(Value, &'a [u8])> {
    let start = payload
        .iter()
        .enumerate()
        .filter(|(_, byte)| **byte == b'{')
        .map(|(index, _)| index)
        .find(|&index| {
            prefixes
                .iter()
                .any(|prefix| payload[index..].starts_with(prefix))
        })?;
    let mut stream = Deserializer::from_slice(&payload[start..]).into_iter::<Value>();
    // Skip malformed or truncated records, as with native conversation metadata.
    let object = stream.next()?.ok()?;
    Some((object, &payload[start + stream.byte_offset()..]))
}
