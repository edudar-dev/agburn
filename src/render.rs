use crate::aggregate::Row;
use crate::metadata::Agent;
use crate::timestamps::Timestamp;
use chrono::{FixedOffset, SecondsFormat};
use serde_json::{Map, Value, json};
use std::fmt::Write;

const SECONDS_PER_MINUTE: u64 = 60;
const SECONDS_PER_HOUR: u64 = 3600;
const SECONDS_PER_DAY: u64 = 86400;
const SHORT_ID_CHARS: usize = 8;
const COST_ROUND_FACTOR: f64 = 1_000_000.0;

const TOKENS_PER_THOUSAND: u64 = 1_000;
const TOKENS_PER_MILLION: u64 = 1_000_000;
const PRETTY_COST_DECIMALS: usize = 3;
const PRETTY_SEPARATOR_EXTRA: usize = 25;
/// Spans the AGENT through DUR columns, so a model line's cost sits under TOTAL.
const PRETTY_MODEL_WIDTH: usize = 57;

/// Output serialization format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputFormat {
    Pretty,
    Csv,
    Json,
    Jsonl,
}

/// Format a token count using compact pretty-table units (`k`, `M`).
pub fn fmt_tokens(n: u64) -> String {
    if n >= TOKENS_PER_MILLION {
        format!("{:.2}M", n as f64 / TOKENS_PER_MILLION as f64)
    } else if n >= TOKENS_PER_THOUSAND {
        format!("{:.1}k", n as f64 / TOKENS_PER_THOUSAND as f64)
    } else {
        n.to_string()
    }
}

/// Format a USD cost rounded to 6 decimals, displaying 2 or 3 decimal places.
pub fn fmt_usd(amount: f64) -> String {
    let formatted = format!("${:.PRETTY_COST_DECIMALS$}", round_cost(amount));
    formatted
        .strip_suffix('0')
        .map_or(formatted.clone(), ToString::to_string)
}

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
    json_array(
        rows.iter()
            .map(|row| row_to_json(row, show_pct, display_offset)),
    )
}

/// Render aggregated rows as newline-delimited compact JSON objects.
pub fn render_jsonl(
    rows: &[Row],
    show_pct: bool,
    display_offset: Option<FixedOffset>,
) -> Result<String, String> {
    json_lines(
        rows.iter()
            .map(|row| row_to_json(row, show_pct, display_offset)),
    )
}

fn json_array(values: impl Iterator<Item = Value>) -> Result<String, String> {
    let values: Vec<Value> = values.collect();
    let mut rendered = serde_json::to_string_pretty(&values).map_err(|err| err.to_string())?;
    rendered.push('\n');
    Ok(rendered)
}

fn json_lines(values: impl Iterator<Item = Value>) -> Result<String, String> {
    let mut rendered = String::new();
    for value in values {
        let line = serde_json::to_string(&value).map_err(|err| err.to_string())?;
        rendered.push_str(&line);
        rendered.push('\n');
    }
    Ok(rendered)
}

/// JSON or JSONL objects of [`row_to_json`] with a `models` array added.
pub fn render_json_by_model(
    rows: &[Row],
    show_pct: bool,
    display_offset: Option<FixedOffset>,
) -> Result<String, String> {
    json_array(
        rows.iter()
            .map(|row| row_to_json_by_model(row, show_pct, display_offset)),
    )
}

/// [`render_json_by_model`] as one compact object per line.
pub fn render_jsonl_by_model(
    rows: &[Row],
    show_pct: bool,
    display_offset: Option<FixedOffset>,
) -> Result<String, String> {
    json_lines(
        rows.iter()
            .map(|row| row_to_json_by_model(row, show_pct, display_offset)),
    )
}

fn row_to_json_by_model(row: &Row, show_pct: bool, display_offset: Option<FixedOffset>) -> Value {
    let models: Vec<Value> = row
        .models()
        .iter()
        .map(|usage| {
            json!({
                "model": usage.model,
                "cost": usage.known_cost().map(round_cost),
                "input_tokens": usage.input_tokens,
                "cache_tokens": usage.cache_tokens,
                "output_tokens": usage.output_tokens,
                "cache_pct": usage.cache_pct(),
            })
        })
        .collect();
    let mut value = row_to_json(row, show_pct, display_offset);
    value["models"] = Value::Array(models);
    value
}

/// CSV with one line per session and model. Cost and token columns are the model's;
/// `main_cost`, `child_cost` and `share_pct` have no per-model value and stay empty.
/// A session without model usage keeps one line with its own totals.
pub fn render_csv_by_model(
    rows: &[Row],
    show_pct: bool,
    display_offset: Option<FixedOffset>,
    include_header: bool,
) -> String {
    let mut out = String::new();
    if include_header {
        let share_hdr = if show_pct { "share_pct," } else { "" };
        let _ = writeln!(
            out,
            "agent,id,model,started,updated,duration_seconds,total_cost,main_cost,child_cost,\
             {share_hdr}kids,input_tokens,cache_tokens,output_tokens,cache_pct,title"
        );
    }
    let share = if show_pct { "," } else { "" };
    let number = |value: Option<f64>| value.map_or_else(String::new, |v| v.to_string());
    let percent = |value: Option<f64>| value.map_or_else(String::new, |v| format!("{v:.1}"));
    for row in rows {
        let (started, _) = format_timestamp_pair(row.started, display_offset);
        let (updated, _) = format_timestamp_pair(row.updated, display_offset);
        let session = format!("{},{}", agent_name(row.key.agent), csv_escape(&row.key.id));
        let span = format!(
            "{},{},{}",
            csv_escape(&started),
            csv_escape(&updated),
            row.duration_seconds()
                .map_or_else(String::new, |s| s.to_string()),
        );
        let title = csv_escape(&row.title);
        let mut line = |model: &str, cost, tokens: [u64; 3], cache| {
            let [input, cached, output] = tokens;
            let _ = writeln!(
                out,
                "{session},{},{span},{},,,{share}{},{input},{cached},{output},{},{title}",
                csv_escape(model),
                number(cost),
                row.kids,
                percent(cache),
            );
        };
        if row.models().is_empty() {
            let tokens = [row.input_tokens, row.cache_tokens, row.output_tokens];
            let cost = Some(round_cost(row.total_cost()));
            line("", cost, tokens, row.cache_pct());
        }
        for usage in row.models() {
            let tokens = [usage.input_tokens, usage.cache_tokens, usage.output_tokens];
            let cost = usage.known_cost().map(round_cost);
            line(&usage.model, cost, tokens, usage.cache_pct());
        }
    }
    out
}

/// Render aggregated rows as CSV with optional header and percentage column.
pub fn render_csv(
    rows: &[Row],
    show_pct: bool,
    display_offset: Option<FixedOffset>,
    include_header: bool,
) -> String {
    let mut out = String::new();
    if include_header {
        let share_hdr = if show_pct { "share_pct," } else { "" };
        let _ = writeln!(
            out,
            "agent,id,started,updated,duration_seconds,total_cost,main_cost,child_cost,{share_hdr}\
             kids,input_tokens,cache_tokens,output_tokens,cache_pct,title"
        );
    }
    for row in rows {
        let (started, _) = format_timestamp_pair(row.started, display_offset);
        let (updated, _) = format_timestamp_pair(row.updated, display_offset);
        let dur = row
            .duration_seconds()
            .map_or_else(String::new, |s| s.to_string());
        let cache = row
            .cache_pct()
            .map_or_else(String::new, |p| format!("{p:.1}"));
        let share = if show_pct {
            format!("{:.1},", row.share_pct)
        } else {
            String::new()
        };
        let _ = writeln!(
            out,
            "{},{},{},{},{dur},{},{},{},{share}{},{},{},{},{cache},{}",
            agent_name(row.key.agent),
            csv_escape(&row.key.id),
            csv_escape(&started),
            csv_escape(&updated),
            round_cost(row.total_cost()),
            round_cost(row.main_cost()),
            round_cost(row.child_cost()),
            row.kids,
            row.input_tokens,
            row.cache_tokens,
            row.output_tokens,
            csv_escape(&row.title),
        );
    }
    out
}

/// [`render_pretty`] with one indented line per model below each session.
pub fn render_pretty_by_model(
    rows: &[Row],
    show_pct: bool,
    display_offset: Option<FixedOffset>,
) -> String {
    pretty_table(rows, show_pct, display_offset, |out, row| {
        let pct = if show_pct { " |       " } else { "" };
        for usage in row.models() {
            let cost = usage.known_cost().map_or_else(|| "-".into(), fmt_usd);
            let cache = usage
                .cache_pct()
                .map_or_else(|| "-".into(), |p| format!("{p:.0}%"));
            let _ = writeln!(
                out,
                "  {:<PRETTY_MODEL_WIDTH$} | {cost:>7} | {:>7} | {:>7}{pct} | {:>4} | \
                 {:>7} | {:>8} | {:>7} | {cache:>6} |",
                sanitize_pretty_title(&usage.model),
                "",
                "",
                "",
                fmt_tokens(usage.input_tokens),
                fmt_tokens(usage.cache_tokens),
                fmt_tokens(usage.output_tokens),
            );
        }
    })
}

/// Render aggregated rows as a human-readable table with sanitized titles.
pub fn render_pretty(rows: &[Row], show_pct: bool, display_offset: Option<FixedOffset>) -> String {
    pretty_table(rows, show_pct, display_offset, |_, _| {})
}

fn pretty_table(
    rows: &[Row],
    show_pct: bool,
    display_offset: Option<FixedOffset>,
    after_row: impl Fn(&mut String, &Row),
) -> String {
    let pct_hdr = if show_pct { " |  SHARE" } else { "" };
    let hdr = format!(
        "AGENT       | ID       | STARTED     | UPDATED     |    DUR |   TOTAL |    MAIN |   \
         CHILD{pct_hdr} | KIDS |      IN |    CACHE |     OUT | CACHE% | CHAT NAME"
    );
    let mut out = format!(
        "{hdr}\n{}\n",
        "-".repeat(hdr.len() + PRETTY_SEPARATOR_EXTRA)
    );
    if rows.is_empty() {
        out.push_str("(no sessions in window yet)\n");
        return out;
    }
    for row in rows {
        let (_, started_fmt) = format_timestamp_pair(row.started, display_offset);
        let (_, updated_fmt) = format_timestamp_pair(row.updated, display_offset);
        let short_id: String = row.key.id.chars().take(SHORT_ID_CHARS).collect();
        let kids = if row.kids > 0 {
            format!("+{}", row.kids)
        } else {
            "0".into()
        };
        let pct = if show_pct {
            format!(" | {:>5.1}%", row.share_pct)
        } else {
            String::new()
        };
        let cache = row
            .cache_pct()
            .map_or_else(|| "-".into(), |p| format!("{p:.0}%"));
        let _ = writeln!(
            out,
            "{:<11} | {:<8} | {:<11} | {:<11} | {:>6} | {:>7} | {:>7} | {:>7}{pct} | \
             {:>4} | {:>7} | {:>8} | {:>7} | {:>6} | {}",
            agent_name(row.key.agent),
            short_id,
            started_fmt,
            updated_fmt,
            fmt_duration(row.duration_seconds()),
            fmt_usd(row.total_cost()),
            fmt_usd(row.main_cost()),
            fmt_usd(row.child_cost()),
            kids,
            fmt_tokens(row.input_tokens),
            fmt_tokens(row.cache_tokens),
            fmt_tokens(row.output_tokens),
            cache,
            sanitize_pretty_title(&row.title),
        );
        after_row(&mut out, row);
    }
    out
}

fn csv_escape(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

fn sanitize_pretty_title(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut chars = title.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            skip_esc_sequence(&mut chars);
        } else if matches!(ch, '\n' | '\r' | '\t') {
            out.push(' ');
        } else if matches!(ch, '\x00'..='\x1f' | '\x7f' | '\u{80}'..='\u{9f}') {
            // Strip terminal control characters that could corrupt pretty-table output.
        } else {
            out.push(ch);
        }
    }
    out
}

fn skip_esc_sequence(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    match chars.peek().copied() {
        Some('[') => {
            chars.next();
            chars.by_ref().find(|ch| ('@'..='~').contains(ch));
        }
        Some(']') => {
            chars.next();
            while let Some(ch) = chars.next() {
                if ch == '\x07' || (ch == '\x1b' && chars.next_if_eq(&'\\').is_some()) {
                    break;
                }
            }
        }
        Some('\x20'..='\x2f') => {
            while chars.next_if(|c| ('\x20'..='\x2f').contains(c)).is_some() {}
            chars.next_if(|c| ('\x30'..='\x7e').contains(c));
        }
        Some('\x40'..='\x7e') => {
            chars.next();
        }
        _ => {}
    }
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
