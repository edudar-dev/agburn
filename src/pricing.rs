pub mod command;
pub mod process;

use serde_json::{Map, Value};

/// Extract session objects without normalizing their fields.
///
/// Accept a raw array or exactly one of `session`, `sessions`, or `data` in an
/// object; other envelope fields are ignored. Multiple supported keys are errors,
/// even when their values agree, so no envelope silently takes precedence.
/// Leading blank lines and complete INFO/WARN/DEBUG/TRACE bracketed log lines
/// are allowed. Embedded JSON in arbitrary text and trailing output are errors.
/// Present cost fields must be finite numbers or finite numeric strings. Present
/// token fields must be nonnegative JSON integers or digit-only decimal strings
/// within u64; decimal-point and exponent forms (including `1.0`) are rejected.
/// Missing and unknown fields are preserved without defaults or normalization.
/// Invalid recognized fields return an error naming the field and session index.
pub fn parse_sessions(output: &str) -> Result<Vec<Map<String, Value>>, String> {
    let json = without_leading_logs(output);
    let value: Value =
        serde_json::from_str(json).map_err(|error| format!("invalid pricing JSON: {error}"))?;
    let sessions = match value {
        Value::Array(sessions) => sessions,
        Value::Object(mut envelope) => {
            let keys: Vec<_> = ["session", "sessions", "data"]
                .into_iter()
                .filter(|key| envelope.contains_key(*key))
                .collect();
            let key = match keys.as_slice() {
                [key] => *key,
                [] => return Err("invalid pricing envelope: missing session list".to_owned()),
                _ => return Err("invalid pricing envelope: multiple session lists".to_owned()),
            };
            match envelope.remove(key) {
                Some(Value::Array(sessions)) => sessions,
                _ => return Err(format!("invalid pricing envelope: {key} must be an array")),
            }
        }
        _ => return Err("invalid pricing envelope: expected an array or object".to_owned()),
    };
    sessions
        .into_iter()
        .enumerate()
        .map(|(index, session)| match session {
            Value::Object(session) => {
                validate_numbers(&session, index)?;
                Ok(session)
            }
            _ => Err(format!(
                "invalid pricing session at index {index}: expected an object"
            )),
        })
        .collect()
}

fn validate_numbers(session: &Map<String, Value>, index: usize) -> Result<(), String> {
    for field in ["totalCost", "costUSD", "cost"] {
        if let Some(value) = session.get(field) {
            let cost = match value {
                Value::Number(number) => number.as_f64(),
                Value::String(number) => number.parse::<f64>().ok(),
                _ => None,
            };
            if !cost.is_some_and(f64::is_finite) {
                return Err(format!(
                    "invalid pricing session at index {index}: {field} must be a finite number or numeric string"
                ));
            }
        }
    }
    for field in [
        "inputTokens",
        "cacheCreationTokens",
        "cacheReadTokens",
        "cachedInputTokens",
        "outputTokens",
        "reasoningOutputTokens",
        "totalTokens",
    ] {
        if let Some(value) = session.get(field) {
            let count = match value {
                Value::Number(number) => number.as_u64(),
                Value::String(number)
                    if !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()) =>
                {
                    number.parse::<u64>().ok()
                }
                _ => None,
            };
            if count.is_none() {
                return Err(format!(
                    "invalid pricing session at index {index}: {field} must be a nonnegative integer within u64"
                ));
            }
        }
    }
    Ok(())
}

fn without_leading_logs(mut output: &str) -> &str {
    loop {
        output = output.trim_start_matches([' ', '\t', '\r', '\n']);
        let Some((line, remaining)) = output.split_once('\n') else {
            return output;
        };
        let is_log = ["[INFO]", "[WARN]", "[DEBUG]", "[TRACE]"]
            .iter()
            .any(|prefix| {
                line.strip_prefix(prefix).is_some_and(|message| {
                    message.is_empty() || message.starts_with([' ', '\t', '\r'])
                })
            });
        if !is_log {
            return output;
        }
        output = remaining;
    }
}
