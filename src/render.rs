mod explorer;
use crate::aggregate::{Row, UNATTRIBUTED_MODEL};
use crate::metadata::Agent;
use crate::timestamps::Timestamp;
use chrono::{FixedOffset, SecondsFormat};
pub use explorer::{
    Emphasis, Inspector, Placement, clip, compact_list, detail_lines, explorer_list,
    inspector_lines, inspector_preview, report_list, subagent_header, watch_details,
    watch_explorer, watch_inspector,
};
use serde_json::{Map, Value, json};
use std::{fmt::Write, ops::Range};
use unicode_width::UnicodeWidthStr;

const SECONDS_PER_MINUTE: u64 = 60;
const SECONDS_PER_HOUR: u64 = 3600;
const SECONDS_PER_DAY: u64 = 86400;
const SHORT_ID_CHARS: usize = 8;
const COST_ROUND_FACTOR: f64 = 1_000_000.0;
// At this magnitude every representable cost is already a whole dollar.
const COST_SCALING_LIMIT: f64 = f64::MAX / COST_ROUND_FACTOR;

const TOKENS_PER_THOUSAND: u64 = 1_000;
const TOKENS_PER_MILLION: u64 = 1_000_000;
const PRETTY_COST_DECIMALS: usize = 3;
const PRETTY_SEPARATOR_EXTRA: usize = 25;
const MODEL_INDENT: &str = "  ";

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

/// Display USD with three decimal places, using scientific notation for extreme costs.
pub fn fmt_usd(amount: f64) -> String {
    if amount.is_finite() && amount.abs() >= COST_SCALING_LIMIT {
        return format!("${amount:.PRETTY_COST_DECIMALS$e}");
    }
    format!("${:.PRETTY_COST_DECIMALS$}", round_cost(amount))
}

pub use fmt_usd as watch_usd;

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
    obj.insert(
        "subagent_cost".into(),
        json!(round_cost(row.subagent_cost())),
    );
    if show_pct {
        obj.insert("share_pct".into(), json!(row.share_pct));
        obj.insert(
            "share_pct_fmt".into(),
            json!(format!("{:.1}%", row.share_pct)),
        );
    }
    obj.insert("subagents".into(), json!(row.subagents));
    obj.insert("input_tokens".into(), json!(row.input_tokens));
    obj.insert("cache_tokens".into(), json!(row.cache_tokens));
    obj.insert("output_tokens".into(), json!(row.output_tokens));
    obj.insert("cache_pct".into(), json!(cache_pct));
    obj.insert("cache_pct_fmt".into(), json!(cache_pct_fmt));
    obj.insert("title".into(), json!(row.title));
    let launcher = row.launcher.as_ref().map(|launcher| {
        json!({
            "agent": agent_name(launcher.key.agent),
            "session_id": launcher.key.id,
            "title": launcher.title,
        })
    });
    obj.insert("launched_by".into(), launcher.unwrap_or(Value::Null));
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

/// [`render_json`] with a `models` array added to each session object.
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
/// `main_cost`, `subagent_cost` and `share_pct` have no per-model value and stay empty.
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
            "agent,id,model,started,updated,duration_seconds,total_cost,main_cost,subagent_cost,\
             {share_hdr}subagents,input_tokens,cache_tokens,output_tokens,cache_pct,title"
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
                row.subagents,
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
            "agent,id,started,updated,duration_seconds,total_cost,main_cost,subagent_cost,{share_hdr}\
             subagents,input_tokens,cache_tokens,output_tokens,cache_pct,title"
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
            round_cost(row.subagent_cost()),
            row.subagents,
            row.input_tokens,
            row.cache_tokens,
            row.output_tokens,
            csv_escape(&row.title),
        );
    }
    out
}

/// Show single priced models inline and indent breakdowns beneath their sessions.
pub fn render_pretty_by_model(
    rows: &[Row],
    show_pct: bool,
    display_offset: Option<FixedOffset>,
) -> String {
    render_models(rows, show_pct, display_offset, "  ", None).text
}

/// The descending order applied to interactive watch sessions.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WatchOrder {
    Updated,
    Total,
}

/// Interactive columns in terminal cells, before the cursor gutter.
#[derive(Default)]
pub struct WatchList {
    pub text: String,
    pub starts: Vec<usize>,
    pub agent_width: usize,
    pub total: Range<usize>,
    pub model: Range<usize>,
    /// First separator after the title in a compact report.
    pub numbers: Option<usize>,
}

/// Render the interactive model breakdown with the active sort column marked.
pub fn watch_models(
    rows: &[Row],
    show_pct: bool,
    display_offset: Option<FixedOffset>,
    order: WatchOrder,
) -> (String, Vec<usize>) {
    let table = render_models(rows, show_pct, display_offset, PIPE_SEPARATOR, Some(order));
    (table.text, table.starts)
}

/// Render interactive session rows with the active sort column marked.
pub fn watch_sessions(
    rows: &[Row],
    show_pct: bool,
    display_offset: Option<FixedOffset>,
    order: WatchOrder,
) -> String {
    render_sessions(rows, show_pct, display_offset, Some(order)).text
}

/// Keep watch's column dividers when displaying model breakdowns.
pub fn render_watch_by_model(
    rows: &[Row],
    show_pct: bool,
    display_offset: Option<FixedOffset>,
) -> String {
    watch_model_table(rows, show_pct, display_offset).0
}

/// Return the watch table and each session's starting line relative to the body.
pub fn watch_model_table(
    rows: &[Row],
    show_pct: bool,
    display_offset: Option<FixedOffset>,
) -> (String, Vec<usize>) {
    let table = render_models(rows, show_pct, display_offset, PIPE_SEPARATOR, None);
    (table.text, table.starts)
}

pub const PIPE_SEPARATOR: &str = " | ";

/// Terminal columns available to the interactive table, excluding the cursor.
pub struct TableLayout {
    pub width: usize,
    pub show_pct: bool,
}

impl TableLayout {
    /// Fit complete session columns to the terminal.
    pub fn sessions(&self, rows: &[Row], offset: FixedOffset, order: WatchOrder) -> WatchList {
        format_sessions(rows, Some(offset), Some(order), PrettyTable::watch(self))
    }

    /// Fit model groups to the terminal using the same columns as the session rows.
    pub fn models(&self, rows: &[Row], offset: FixedOffset, order: WatchOrder) -> WatchList {
        format_models(rows, Some(offset), Some(order), PrettyTable::watch(self))
    }
}

/// Render model rows with their layout. Watch supplies an active sort order.
pub fn render_models(
    rows: &[Row],
    show_pct: bool,
    display_offset: Option<FixedOffset>,
    separator: &'static str,
    order: Option<WatchOrder>,
) -> WatchList {
    format_models(
        rows,
        display_offset,
        order,
        PrettyTable::new(show_pct, separator),
    )
}

fn format_models(
    rows: &[Row],
    display_offset: Option<FixedOffset>,
    order: Option<WatchOrder>,
    mut table: PrettyTable,
) -> WatchList {
    let mut lines = Vec::new();
    let mut starts = Vec::with_capacity(rows.len());
    for row in rows {
        starts.push(lines.len());
        let mut session = session_cells(row, display_offset);
        match row.models() {
            [] => session[MODEL_COLUMN] = "-".into(),
            [usage] if usage.known_cost().is_some() => {
                session[MODEL_COLUMN] = sanitize_pretty_title(&usage.model);
            }
            models => {
                let count = models
                    .iter()
                    .filter(|usage| usage.model != UNATTRIBUTED_MODEL)
                    .count();
                let suffix = if count == 1 { "" } else { "s" };
                session[MODEL_COLUMN] = format!("{count} model{suffix}");
                lines.push(session);
                lines.extend(models.iter().map(model_cells));
                continue;
            }
        }
        lines.push(session);
    }
    for line in &lines {
        table.fit(line);
    }
    table.fit_terminal();
    let mut out = table.start(rows.is_empty(), order);
    for line in lines {
        table.write(&mut out, &line, order);
    }
    table.layout(out, starts)
}

/// Render aggregated rows as a human-readable table with sanitized titles.
pub fn render_pretty(rows: &[Row], show_pct: bool, display_offset: Option<FixedOffset>) -> String {
    render_sessions(rows, show_pct, display_offset, None).text
}

/// Render session rows with their layout. Watch supplies an active sort order.
pub fn render_sessions(
    rows: &[Row],
    show_pct: bool,
    display_offset: Option<FixedOffset>,
    order: Option<WatchOrder>,
) -> WatchList {
    format_sessions(
        rows,
        display_offset,
        order,
        PrettyTable::new(show_pct, PIPE_SEPARATOR),
    )
}

fn format_sessions(
    rows: &[Row],
    display_offset: Option<FixedOffset>,
    order: Option<WatchOrder>,
    mut table: PrettyTable,
) -> WatchList {
    table.widths[MODEL_COLUMN] = 0;
    let lines: Vec<_> = rows
        .iter()
        .map(|row| session_cells(row, display_offset))
        .collect();
    for line in &lines {
        table.fit(line);
    }
    table.fit_terminal();
    let mut out = table.start(rows.is_empty(), order);
    for line in lines {
        table.write(&mut out, &line, order);
    }
    let starts = if order.is_some() {
        (0..rows.len()).collect()
    } else {
        Vec::new()
    };
    table.layout(out, starts)
}

// Padding sets the default column widths. Model reports expand them to fit.
#[rustfmt::skip]
const PRETTY_HEADER: [&str; 16] = [
    "AGENT      ", "ID      ", "STARTED    ", "UPDATED    ", "   DUR", "MODEL",
    "  TOTAL", "   MAIN", "SUBAGENT COST", " SHARE", "SUBAGENTS", "     IN", "   CACHE",
    "    OUT", "CACHE%", "CHAT NAME",
];
const PRETTY_COLUMNS: usize = PRETTY_HEADER.len();
const ID_COLUMN: usize = 1;
const UPDATED_COLUMN: usize = 3;
const DURATION_COLUMN: usize = 4;
const MODEL_COLUMN: usize = 5;
const TOTAL_COLUMN: usize = 6;
const SHARE_COLUMN: usize = 9;
const INPUT_COLUMN: usize = 11;
const CACHE_COLUMN: usize = 12;
const OUTPUT_COLUMN: usize = 13;
const CACHE_PCT_COLUMN: usize = 14;
const TITLE_COLUMN: usize = PRETTY_COLUMNS - 1;
type PrettyCells = [String; PRETTY_COLUMNS];

struct PrettyTable {
    widths: [usize; PRETTY_COLUMNS],
    separator: &'static str,
    terminal_width: Option<usize>,
}

impl PrettyTable {
    fn new(show_pct: bool, separator: &'static str) -> Self {
        let mut widths = PRETTY_HEADER.map(str::len);
        if !show_pct {
            widths[SHARE_COLUMN] = 0;
        }
        Self {
            widths,
            separator,
            terminal_width: None,
        }
    }

    fn watch(layout: &TableLayout) -> Self {
        Self {
            terminal_width: Some(layout.width),
            ..Self::new(layout.show_pct, PIPE_SEPARATOR)
        }
    }

    /// Retain the active sort and model costs before secondary columns.
    fn fit_terminal(&mut self) {
        let Some(width) = self.terminal_width else {
            return;
        };
        const STARTED: usize = 2;
        for column in [DURATION_COLUMN, STARTED, ID_COLUMN] {
            if self.column(TOTAL_COLUMN).end <= width {
                break;
            }
            self.widths[column] = 0;
        }
        const AGENT: usize = 0;
        let model_width = self.widths[MODEL_COLUMN];
        for column in [AGENT, MODEL_COLUMN, UPDATED_COLUMN] {
            if self.widths[MODEL_COLUMN] > 0 {
                let without_model = self.column(TOTAL_COLUMN).end - self.widths[MODEL_COLUMN];
                self.widths[MODEL_COLUMN] = width
                    .saturating_sub(without_model)
                    .min(model_width)
                    .max(PRETTY_HEADER[MODEL_COLUMN].len());
            }
            if self.column(TOTAL_COLUMN).end <= width {
                break;
            }
            self.widths[column] = 0;
        }
        if self.column(TOTAL_COLUMN).end > width {
            self.widths.fill(0);
            return;
        }
        for column in TOTAL_COLUMN + 1..TITLE_COLUMN {
            if self.column(column).end > width {
                self.widths[column..].fill(0);
                return;
            }
        }
        // The wider subagent columns can leave too little room for the title.
        // Yield trailing token columns to the title when the numeric report fits.
        let title_space = self.separator.width() + PRETTY_HEADER[TITLE_COLUMN].len();
        for column in (INPUT_COLUMN..TITLE_COLUMN).rev() {
            if self.column(column).end + title_space <= width {
                break;
            }
            self.widths[column] = 0;
        }
        self.widths[TITLE_COLUMN] = width.saturating_sub(self.column(TITLE_COLUMN).start);
    }

    fn fit(&mut self, line: &PrettyCells) {
        for (width, cell) in self.widths[..TITLE_COLUMN].iter_mut().zip(line) {
            if *width > 0 {
                *width = (*width).max(cell.width());
            }
        }
    }

    fn column(&self, index: usize) -> Range<usize> {
        let start = self.widths[..index]
            .iter()
            .filter(|&&width| width > 0)
            .map(|width| width + self.separator.width())
            .sum::<usize>();
        start..start + self.widths[index]
    }

    fn layout(&self, text: String, starts: Vec<usize>) -> WatchList {
        WatchList {
            text,
            starts,
            agent_width: self.widths[0],
            total: self.column(TOTAL_COLUMN),
            model: self.column(MODEL_COLUMN),
            numbers: None,
        }
    }

    fn start(&self, is_empty: bool, order: Option<WatchOrder>) -> String {
        let mut out = String::new();
        let mut header = PRETTY_HEADER;
        match order {
            Some(WatchOrder::Updated) => header[UPDATED_COLUMN] = "UPDATED ↓",
            Some(WatchOrder::Total) => header[TOTAL_COLUMN] = "↓ TOTAL",
            None => {}
        }
        self.write(&mut out, &header, order);
        out.push_str(&"-".repeat(out.trim_end_matches('\n').width() + PRETTY_SEPARATOR_EXTRA));
        out.push('\n');
        if is_empty {
            out.push_str("(no sessions in window yet)\n");
        }
        out
    }

    fn write(
        &self,
        out: &mut String,
        cells: &[impl AsRef<str>; PRETTY_COLUMNS],
        order: Option<WatchOrder>,
    ) {
        for (index, (cell, width)) in cells.iter().zip(self.widths).enumerate() {
            if width == 0 {
                continue;
            }
            if index > 0 && self.widths[..index].iter().any(|&width| width > 0) {
                out.push_str(self.separator);
            }
            let value = cell.as_ref();
            if index == TITLE_COLUMN && self.terminal_width.is_some() {
                out.push_str(&explorer::shorten(value.to_owned(), width));
            } else if index == TITLE_COLUMN {
                out.push_str(value);
            } else if index == MODEL_COLUMN || (index == ID_COLUMN && order.is_some()) {
                // Rust's format widths count characters, not terminal columns.
                let value = clip(value, width);
                let padding = width.saturating_sub(value.width());
                let _ = write!(out, "{value}{:padding$}", "");
            } else if index < DURATION_COLUMN {
                let _ = write!(out, "{value:<width$}");
            } else {
                let _ = write!(out, "{value:>width$}");
            }
        }
        out.push('\n');
    }
}

fn pretty_cache_pct(pct: Option<f64>) -> String {
    pct.map_or_else(|| "-".into(), |p| format!("{p:.0}%"))
}

fn session_cells(row: &Row, offset: Option<FixedOffset>) -> PrettyCells {
    [
        agent_name(row.key.agent).into(),
        row.key.id.chars().take(SHORT_ID_CHARS).collect(),
        format_timestamp_pair(row.started, offset).1,
        format_timestamp_pair(row.updated, offset).1,
        fmt_duration(row.duration_seconds()),
        String::new(),
        fmt_usd(row.total_cost()),
        fmt_usd(row.main_cost()),
        fmt_usd(row.subagent_cost()),
        format!("{:.1}%", row.share_pct),
        if row.subagents > 0 {
            format!("+{}", row.subagents)
        } else {
            "0".into()
        },
        fmt_tokens(row.input_tokens),
        fmt_tokens(row.cache_tokens),
        fmt_tokens(row.output_tokens),
        pretty_cache_pct(row.cache_pct()),
        sanitize_pretty_title(&row.title),
    ]
}

fn model_cells(usage: &crate::pricing::session::ModelUsage) -> PrettyCells {
    let mut cells = PrettyCells::default();
    cells[MODEL_COLUMN] = format!("{MODEL_INDENT}{}", sanitize_pretty_title(&usage.model));
    cells[TOTAL_COLUMN] = usage.known_cost().map_or_else(|| "-".into(), fmt_usd);
    cells[INPUT_COLUMN] = fmt_tokens(usage.input_tokens);
    cells[CACHE_COLUMN] = fmt_tokens(usage.cache_tokens);
    cells[OUTPUT_COLUMN] = fmt_tokens(usage.output_tokens);
    cells[CACHE_PCT_COLUMN] = pretty_cache_pct(usage.cache_pct());
    cells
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

/// Canonical label shared by interactive and streamed reports.
pub fn agent_name(agent: Agent) -> &'static str {
    match agent {
        Agent::Claude => "claude",
        Agent::Codex => "codex",
        Agent::Antigravity => "antigravity",
    }
}

fn round_cost(value: f64) -> f64 {
    if value.abs() >= COST_SCALING_LIMIT {
        return value;
    }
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
