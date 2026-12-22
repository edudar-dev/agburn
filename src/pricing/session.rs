use super::{cost_value, count_value, validate_numbers};
use crate::metadata::{Agent, SessionKey};
use crate::timestamps::{Timestamp, parse_timestamp};
use serde_json::{Map, Value};
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct PricedSession {
    pub key: SessionKey,
    pub cost: f64,
    pub input_tokens: u64,
    pub cache_tokens: u64,
    pub output_tokens: u64,
    pub started: Option<Timestamp>,
    pub updated: Option<Timestamp>,
    pub models: Vec<ModelUsage>,
}

/// One model's share of a session or session tree.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelUsage {
    pub model: String,
    pub cost: f64,
    /// ccusage had no price for some of this usage, so `cost` may be incomplete.
    pub is_unpriced: bool,
    pub input_tokens: u64,
    pub cache_tokens: u64,
    pub output_tokens: u64,
}

/// Normalize the default unified ccusage schema, normally after `parse_sessions`.
/// Revalidate numeric fields for manually constructed maps; return indexed errors.
/// Missing agent means Claude; unsupported string agents are deliberately excluded.
/// IDs use first-present period/sessionId/id, extracting embedded UUID/agent-* IDs
/// or the path stem. Missing/blank/non-string IDs and non-string agents are errors.
/// Cost uses first-present totalCost/costUSD/cost; cache uses first-present
/// cacheReadTokens/cachedInputTokens. Zero wins over later aliases. Missing numbers
/// default to zero. Input includes cacheCreationTokens (checked u64 addition), cache
/// reads stay separate, and outputTokens already includes reasoning. Costs remain
/// unrounded. Activity timestamps extract `started` (top-level `firstActivity`, then
/// `metadata.firstActivity`) and `updated` (`metadata.lastActivity`, then top-level
/// `lastActivity`), returning `None` when absent, non-string or unparseable.
/// Preserve duplicate records and order for subsequent aggregation.
/// `models` comes from `modelBreakdowns`; a malformed entry is skipped rather than
/// failing the report, and aggregation lists its usage as unattributed.
pub fn normalize_unified_sessions(
    sessions: &[Map<String, Value>],
) -> Result<Vec<PricedSession>, String> {
    normalize_sessions(sessions, None)
}

/// Normalize a focused single-agent ccusage report (`ccusage <agent> session --json`).
///
/// Missing `agent` defaults to `agent` rather than `Agent::Claude`; rows with a
/// string `agent` for another agent are skipped, and non-string `agent` values
/// return an indexed error. All other field extraction matches `normalize_unified_sessions`.
pub fn normalize_focused_sessions(
    sessions: &[Map<String, Value>],
    agent: Agent,
) -> Result<Vec<PricedSession>, String> {
    normalize_sessions(sessions, Some(agent))
}

fn parse_agent(raw: &str) -> Option<Agent> {
    match raw.to_ascii_lowercase().as_str() {
        "claude" => Some(Agent::Claude),
        "codex" => Some(Agent::Codex),
        "antigravity" => Some(Agent::Antigravity),
        _ => None,
    }
}

fn normalize_sessions(
    sessions: &[Map<String, Value>],
    focused_agent: Option<Agent>,
) -> Result<Vec<PricedSession>, String> {
    let mut normalized = Vec::new();
    for (index, session) in sessions.iter().enumerate() {
        let error = |message| format!("invalid pricing session at index {index}: {message}");
        let agent = match session.get("agent") {
            None => focused_agent.unwrap_or(Agent::Claude),
            Some(Value::String(raw)) => match parse_agent(raw) {
                Some(parsed) if focused_agent.is_none_or(|target| parsed == target) => parsed,
                _ => continue,
            },
            Some(_) => return Err(error("agent must be a string")),
        };
        let id = ["period", "sessionId", "id"]
            .iter()
            .find_map(|field| session.get(*field))
            .and_then(Value::as_str)
            .and_then(session_id)
            .ok_or_else(|| error("session ID (period/sessionId/id) must be a nonblank string"))?;
        validate_numbers(session, index)?;
        let count = |field| session.get(field).and_then(count_value).unwrap_or(0);
        let input_tokens = count("inputTokens")
            .checked_add(count("cacheCreationTokens"))
            .ok_or_else(|| error("inputTokens + cacheCreationTokens exceeds u64"))?;
        let extra = session.get("metadata").and_then(Value::as_object);
        let started = extract_timestamp(
            session.get("firstActivity"),
            extra.and_then(|map| map.get("firstActivity")),
        );
        let updated = extract_timestamp(
            extra.and_then(|map| map.get("lastActivity")),
            session.get("lastActivity"),
        );
        normalized.push(PricedSession {
            key: SessionKey { agent, id },
            cost: ["totalCost", "costUSD", "cost"]
                .iter()
                .find_map(|field| session.get(*field))
                .and_then(cost_value)
                .unwrap_or(0.0),
            input_tokens,
            cache_tokens: ["cacheReadTokens", "cachedInputTokens"]
                .iter()
                .find_map(|field| session.get(*field))
                .and_then(count_value)
                .unwrap_or(0),
            output_tokens: count("outputTokens"),
            started,
            updated,
            models: session
                .get("modelBreakdowns")
                .and_then(Value::as_array)
                .map(|entries| entries.iter().filter_map(model_usage).collect())
                .unwrap_or_default(),
        });
    }
    Ok(normalized)
}

fn model_usage(entry: &Value) -> Option<ModelUsage> {
    let entry = entry.as_object()?;
    let model = entry.get("modelName")?.as_str()?.trim();
    if model.is_empty() {
        return None;
    }
    let count = |field| entry.get(field).map_or(Some(0), count_value);
    Some(ModelUsage {
        model: model.to_owned(),
        cost: entry.get("cost").map_or(Some(0.0), cost_value)?,
        is_unpriced: entry.get("missingPricing") == Some(&Value::Bool(true)),
        input_tokens: count("inputTokens")?.checked_add(count("cacheCreationTokens")?)?,
        cache_tokens: count("cacheReadTokens")?,
        output_tokens: count("outputTokens")?,
    })
}

fn extract_timestamp(primary: Option<&Value>, fallback: Option<&Value>) -> Option<Timestamp> {
    [primary, fallback]
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .find_map(parse_timestamp)
}

fn session_id(raw: &str) -> Option<String> {
    const UUID_LENGTH: usize = 36;
    let raw = raw.trim();
    for (offset, _) in raw.char_indices() {
        let tail = &raw[offset..];
        if let Some(uuid) = tail.get(..UUID_LENGTH)
            && uuid.bytes().enumerate().all(|(index, byte)| {
                if [8, 13, 18, 23].contains(&index) {
                    byte == b'-'
                } else {
                    byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
                }
            })
        {
            return Some(uuid.to_owned());
        }
        if let Some(suffix) = tail.strip_prefix("agent-") {
            let length = suffix
                .bytes()
                .take_while(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(byte))
                .count();
            if length > 0 {
                return Some(tail[.."agent-".len() + length].to_owned());
            }
        }
    }
    let basename = raw.rsplit(['/', '\\']).next()?;
    Path::new(basename)
        .file_stem()?
        .to_str()
        .filter(|id| !id.trim().is_empty())
        .map(str::to_owned)
}
