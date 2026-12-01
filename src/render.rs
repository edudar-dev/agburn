use crate::aggregate::Row;
use crate::metadata::Agent;
use crate::timestamps::Timestamp;
use chrono::{FixedOffset, SecondsFormat};
use serde_json::{Map, Value, json};

const SECONDS_PER_MINUTE: u64 = 60;
const SECONDS_PER_HOUR: u64 = 3600;
const SECONDS_PER_DAY: u64 = 86400;
const SHORT_ID_CHARS: usize = 8;
const COST_ROUND_FACTOR: f64 = 1_000_000.0;

/// Format elapsed seconds using the compact pretty/JSON display units.
pub fn fmt_duration(seconds: Option<u64>) -> String {
    let Some(s) = seconds else {
        return "-".into();
    };
    if s < SECONDS_PER_MINUTE {
        format!("{s}s")
    } else if s < SECONDS_PER_HOUR {
        format!("{}m", s / SECONDS_PER_MINUTE)
    } else if s < SECONDS_PER_DAY {
        let hours = s / SECONDS_PER_HOUR;
        let minutes = (s % SECONDS_PER_HOUR) / SECONDS_PER_MINUTE;
        format!("{hours}h{minutes:02}m")
    } else {
        let days = s / SECONDS_PER_DAY;
        let hours = (s % SECONDS_PER_DAY) / SECONDS_PER_HOUR;
        format!("{days}d{hours}h")
    }
}

/// Convert an aggregated session row into its JSON object representation.
pub fn row_to_json(row: &Row, show_pct: bool, display_offset: Option<FixedOffset>) -> Value {
    let (started, started_fmt) = format_timestamp_pair(row.started, display_offset);
    let (updated, updated_fmt) = format_timestamp_pair(row.updated, display_offset);
    let duration_seconds = row.duration_seconds();
    let cache_pct = row.cache_pct();
    let cache_pct_fmt = match cache_pct {
        Some(pct) => format!("{pct:.0}%"),
        None => "-".into(),
    };
    let short_id: String = row.key.id.chars().take(SHORT_ID_CHARS).collect();

    let mut obj = Map::new();
    obj.insert("agent".into(), json!(agent_name(row.key.agent)));
    obj.insert("id".into(), json!(row.key.id));
    obj.insert("short_id".into(), json!(short_id));
    obj.insert("started".into(), json!(started));
    obj.insert("updated".into(), json!(updated));
    obj.insert("started_fmt".into(), json!(started_fmt));
    obj.insert("updated_fmt".into(), json!(updated_fmt));
    obj.insert("duration_seconds".into(), json!(duration_seconds));
    obj.insert("duration_fmt".into(), json!(fmt_duration(duration_seconds)));
    obj.insert("total_cost".into(), json!(round_cost(row.total_cost())));
    obj.insert("main_cost".into(), json!(round_cost(row.main_cost())));
    obj.insert("child_cost".into(), json!(round_cost(row.child_cost())));
    if show_pct {
        obj.insert("share_pct".into(), json!(row.share_pct));
        obj.insert(
            "share_pct_fmt".into(),
            json!(format!("{:.1}%", row.share_pct)),
        );
    }
    obj.insert("kids".into(), json!(row.kids));
    obj.insert("input_tokens".into(), json!(row.input_tokens));
    obj.insert("cache_tokens".into(), json!(row.cache_tokens));
    obj.insert("output_tokens".into(), json!(row.output_tokens));
    obj.insert("cache_pct".into(), json!(cache_pct));
    obj.insert("cache_pct_fmt".into(), json!(cache_pct_fmt));
    obj.insert("title".into(), json!(row.title));
    Value::Object(obj)
}

/// Render aggregated rows as a pretty-printed JSON array with a trailing newline.
pub fn render_json(
    rows: &[Row],
    show_pct: bool,
    display_offset: Option<FixedOffset>,
) -> Result<String, String> {
    let values: Vec<Value> = rows
        .iter()
        .map(|row| row_to_json(row, show_pct, display_offset))
        .collect();
    let mut rendered = serde_json::to_string_pretty(&values).map_err(|err| err.to_string())?;
    rendered.push('\n');
    Ok(rendered)
}

fn agent_name(agent: Agent) -> &'static str {
    match agent {
        Agent::Claude => "claude",
        Agent::Codex => "codex",
        Agent::Antigravity => "antigravity",
    }
}

fn round_cost(value: f64) -> f64 {
    let rounded = (value * COST_ROUND_FACTOR).round() / COST_ROUND_FACTOR;
    if rounded == 0.0 { 0.0 } else { rounded }
}

fn format_timestamp_pair(
    ts: Option<Timestamp>,
    display_offset: Option<FixedOffset>,
) -> (String, String) {
    let Some(ts) = ts else {
        return (String::new(), "-".into());
    };
    let shifted = match display_offset {
        Some(offset) => ts.with_timezone(&offset),
        None => ts,
    };
    let format = if shifted.timestamp_subsec_micros() == 0 {
        SecondsFormat::Secs
    } else {
        SecondsFormat::Micros
    };
    let iso = shifted.to_rfc3339_opts(format, false);
    let fmt = shifted.format("%m-%d %H:%M").to_string();
    (iso, fmt)
}
