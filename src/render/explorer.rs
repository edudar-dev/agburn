use super::{
    DURATION_COLUMN, Row, TITLE_COLUMN, TOTAL_COLUMN, UPDATED_COLUMN, WatchList, WatchOrder,
    session_cells,
};
use crate::timestamps::Timestamp;
use chrono::FixedOffset;
use unicode_width::UnicodeWidthStr;

const MIN_TITLE: usize = 12;
const STARTED: usize = 2;
const MAIN: usize = 7;
const SUBAGENT_COST: usize = 8;
const SUBAGENTS: usize = 10;
const AGENT: usize = 0;
const GAP: usize = 2;

/// Render a compact watch list within the space available after the cursor.
pub fn watch_explorer(
    rows: &[Row],
    offset: FixedOffset,
    order: WatchOrder,
    width: usize,
) -> String {
    explorer_list(rows, offset, order, width).text
}

/// Include the total column position for watch styling.
pub fn explorer_list(
    rows: &[Row],
    offset: FixedOffset,
    order: WatchOrder,
    width: usize,
) -> WatchList {
    compact_list(rows, offset, order, width, None)
}

fn subagent_share(row: &Row, parent: &Row) -> String {
    const PERCENT: f64 = 100.0;
    let subtotal = parent.subagent_cost();
    if subtotal == 0.0 {
        return "-".into();
    }
    let share = row.total_cost() / subtotal * PERCENT;
    format!("{share:.1}%")
}

/// Fit the parent title after the amounts so a long title cannot hide the subtotal.
pub fn subagent_header(parent: &Row, width: usize) -> String {
    let noun = if parent.subagents == 1 {
        "subagent"
    } else {
        "subagents"
    };
    let amounts = format!(
        "  {} {noun}  SUBAGENT COST {}  TOTAL {}  ",
        parent.subagents,
        super::fmt_usd(parent.subagent_cost()),
        super::fmt_usd(parent.total_cost())
    );
    let title = super::sanitize_pretty_title(&parent.title);
    let title = shorten(title, width.saturating_sub(amounts.width()));
    let text = format!("{amounts}{title}");
    clip(&text, width).to_owned()
}

/// Mark activity relative to the successful report, including the five-minute boundary.
fn recent(updated: Option<Timestamp>, refreshed: Timestamp) -> bool {
    const WINDOW: chrono::TimeDelta = chrono::TimeDelta::minutes(5);
    updated.is_some_and(|time| (chrono::TimeDelta::zero()..=WINDOW).contains(&(refreshed - time)))
}

/// In the subagent list, show each contribution's share of the subagent cost.
pub fn compact_list(
    rows: &[Row],
    offset: FixedOffset,
    order: WatchOrder,
    width: usize,
    parent: Option<&Row>,
) -> WatchList {
    list(rows, offset, order, width, parent, None)
}

/// Render the report with activity markers tied to its refresh time.
pub fn report_list(
    rows: &[Row],
    refreshed: Timestamp,
    order: WatchOrder,
    width: usize,
    parent: Option<&Row>,
) -> WatchList {
    list(
        rows,
        *refreshed.offset(),
        order,
        width,
        parent,
        Some(refreshed),
    )
}

fn list(
    rows: &[Row],
    offset: FixedOffset,
    order: WatchOrder,
    width: usize,
    parent: Option<&Row>,
    refreshed: Option<Timestamp>,
) -> WatchList {
    let mut header = super::PRETTY_HEADER.map(|cell| cell.trim().to_owned());
    header[TITLE_COLUMN] = if parent.is_some() {
        "SUBAGENT"
    } else {
        "SESSION"
    }
    .into();
    match order {
        WatchOrder::Updated => header[UPDATED_COLUMN] = "UPDATED ↓".into(),
        WatchOrder::Total => header[TOTAL_COLUMN] = "TOTAL ↓".into(),
    }
    if parent.is_some() {
        header[SUBAGENTS] = "SHARE".into();
    }
    let mut lines = vec![header];
    lines.extend(rows.iter().map(|row| {
        let mut cells = session_cells(row, Some(offset));
        if let Some(now) = refreshed {
            cells[TOTAL_COLUMN] = super::watch_usd(row.total_cost());
            if let Some((hours, minutes)) = cells[DURATION_COLUMN].split_once("h0")
                && minutes.ends_with('m')
            {
                cells[DURATION_COLUMN] = format!("{hours}h{minutes}");
            }
            if let Some(updated) = row.updated {
                let marker = if recent(Some(updated), now) {
                    "● "
                } else {
                    ""
                };
                cells[UPDATED_COLUMN] =
                    format!("{marker}{}", updated.with_timezone(&offset).format("%H:%M"));
            }
            if row.subagents == 0 {
                cells[SUBAGENTS] = "·".into();
            }
        }
        if let Some(parent) = parent {
            cells[SUBAGENTS] = subagent_share(row, parent);
        }
        cells
    }));
    let mut widths = [0; super::PRETTY_COLUMNS];
    let mut remaining = width.saturating_sub(if refreshed.is_some() { GAP } else { 0 });
    let columns = if parent.is_some() {
        [
            TOTAL_COLUMN,
            SUBAGENTS,
            AGENT,
            UPDATED_COLUMN,
            DURATION_COLUMN,
        ]
    } else {
        [
            TOTAL_COLUMN,
            AGENT,
            UPDATED_COLUMN,
            DURATION_COLUMN,
            SUBAGENTS,
        ]
    };
    for column in columns {
        let needed = lines
            .iter()
            .map(|line| line[column].width())
            .max()
            .unwrap_or(0);
        let needed = if refreshed.is_some() {
            report_width(column, needed)
        } else {
            needed
        };
        if refreshed.is_some()
            && width < 68
            && matches!(column, DURATION_COLUMN | SUBAGENTS)
            && parent.is_none()
        {
            continue;
        }
        if column == TOTAL_COLUMN || remaining >= needed + GAP + MIN_TITLE {
            widths[column] = needed;
            remaining = remaining.saturating_sub(needed + GAP);
        }
    }
    // On very small terminals the price takes priority over the title gutter.
    let numeric_padding = refreshed.is_some() && width >= widths[TOTAL_COLUMN] + GAP;
    let mut out = String::new();
    for (index, line) in lines.iter().enumerate() {
        for column in [
            AGENT,
            TITLE_COLUMN,
            UPDATED_COLUMN,
            DURATION_COLUMN,
            SUBAGENTS,
            TOTAL_COLUMN,
        ] {
            let value = &line[column];
            let size = widths[column];
            if column == TITLE_COLUMN {
                if remaining == 0 {
                    continue;
                }
                let title = shorten(value.clone(), remaining);
                out.push_str(&title);
                out.push_str(&" ".repeat(remaining - title.width()));
            } else if size > 0 {
                if column == AGENT {
                    out.push_str(&format!("{value:<size$}"));
                } else {
                    if numeric_padding {
                        out.push('│');
                    }
                    out.push_str(&" ".repeat(size.saturating_sub(value.width())));
                    out.push_str(value);
                    if numeric_padding {
                        out.push(' ');
                    }
                }
            } else {
                continue;
            }
            if column != TOTAL_COLUMN
                && (refreshed.is_none() || matches!(column, AGENT | TITLE_COLUMN))
            {
                out.push_str("  ");
            }
        }
        out.push('\n');
        if index == 0 {
            out.push_str(&"-".repeat(width));
            out.push('\n');
        }
    }
    if rows.is_empty() {
        out.push_str("(no sessions in window yet)\n");
    }
    let end = width.saturating_sub(usize::from(numeric_padding));
    let start = end.saturating_sub(widths[TOTAL_COLUMN]);
    WatchList {
        text: out,
        starts: (0..rows.len()).collect(),
        agent_width: widths[AGENT],
        total: start..end,
        model: 0..0,
        numbers: numeric_padding
            .then(|| widths[AGENT] + usize::from(widths[AGENT] > 0) * GAP + remaining + GAP),
    }
}

/// Reserve the design's numeric columns, expanding for larger values.
fn report_width(column: usize, needed: usize) -> usize {
    let minimum = match column {
        AGENT => 11,
        UPDATED_COLUMN => 9,
        DURATION_COLUMN => 7,
        SUBAGENTS => super::PRETTY_HEADER[SUBAGENTS].len(),
        TOTAL_COLUMN => 8,
        _ => 0,
    };
    minimum.max(needed)
}

/// Stop at a character boundary before the terminal would wrap.
pub fn clip(line: &str, columns: usize) -> &str {
    if line.is_ascii() {
        return &line[..line.len().min(columns)];
    }
    if line.width() <= columns {
        return line;
    }
    // A variation selector can change the width of the preceding character.
    let mut end = 0;
    for (index, ch) in line.char_indices() {
        let next = index + ch.len_utf8();
        if line[..next].width() > columns {
            break;
        }
        end = next;
    }
    &line[..end]
}

/// Keep the list page size stable when selection changes.
pub fn watch_inspector(row: &Row, offset: FixedOffset, width: usize) -> Vec<String> {
    inspector_lines(row, offset, width, |line, _| line.trim().to_owned())
}

/// Decorate each field after clipping to the inspector width.
pub fn inspector_lines(
    row: &Row,
    offset: FixedOffset,
    width: usize,
    paint: impl Fn(String, bool) -> String,
) -> Vec<String> {
    inspector_preview(row, offset, width, usize::MAX, paint)
}

/// Fit the model preview to the available height without changing the list page on selection.
pub fn inspector_preview(
    row: &Row,
    offset: FixedOffset,
    width: usize,
    height: usize,
    paint: impl Fn(String, bool) -> String,
) -> Vec<String> {
    Inspector::root(row, offset, width).preview(height, paint)
}

/// The same session fields drive both the adaptive preview and full details.
pub struct Inspector<'a> {
    pub row: &'a Row,
    pub offset: FixedOffset,
    pub width: usize,
    pub parent: Option<&'a Row>,
}

impl<'a> Inspector<'a> {
    fn root(row: &'a Row, offset: FixedOffset, width: usize) -> Self {
        Self {
            row,
            offset,
            width,
            parent: None,
        }
    }

    pub fn preview(&self, height: usize, paint: impl Fn(String, bool) -> String) -> Vec<String> {
        self.fields(height, MAX_MODELS, Placement::Beside)
            .into_iter()
            .map(|parts| {
                let agent = parts
                    .iter()
                    .any(|(_, role)| matches!(role, Emphasis::Agent));
                paint(parts.into_iter().map(|(text, _)| text).collect(), agent)
            })
            .collect()
    }

    /// Paint each span after fitting the preview to the available terminal cells.
    pub fn styled_preview(
        &self,
        height: usize,
        placement: Placement,
        paint: impl Fn(&str, Emphasis) -> String,
    ) -> Vec<String> {
        let needed = match placement {
            Placement::Beside => self.row.models().len().clamp(1, MAX_MODELS),
            Placement::Below => MAX_MODELS,
        };
        self.fields(height, needed, placement)
            .into_iter()
            .map(|parts| {
                parts
                    .into_iter()
                    .map(|(text, role)| paint(&text, role))
                    .collect()
            })
            .collect()
    }

    fn fields(&self, height: usize, needed: usize, placement: Placement) -> Vec<Line> {
        use Emphasis::*;
        let row = self.row;
        let cells = session_cells(row, Some(self.offset));
        let id = format!("#{}", super::sanitize_pretty_title(&cells[1]));
        let time = |stamp: Option<Timestamp>| {
            stamp.map_or_else(
                || "-".into(),
                |t| t.with_timezone(&self.offset).format("%H:%M").to_string(),
            )
        };
        let amount = super::watch_usd;
        let tokens = |count| {
            let value = super::fmt_tokens(count);
            match value.strip_suffix(".0k") {
                Some(whole) => format!("{whole}k"),
                None => value,
            }
        };
        let costs = if let Some(parent) = self.parent {
            [
                ("Total", amount(row.total_cost()), Bold),
                ("Duration", cells[DURATION_COLUMN].clone(), Text),
                ("Share of subagent cost", subagent_share(row, parent), Text),
            ]
        } else {
            [
                ("Main", amount(row.main_cost()), Bold),
                ("Subagent cost", amount(row.subagent_cost()), Bold),
                ("Subagents", format!("{} →", row.subagents), Action),
            ]
        };
        let usage = [
            ("Input", tokens(row.input_tokens), Text),
            ("Cache", tokens(row.cache_tokens), Text),
            ("Output", tokens(row.output_tokens), Text),
        ];
        let times = [
            ("Started", time(row.started), Text),
            ("Updated", time(row.updated), Text),
            ("Cache hit", cells[super::CACHE_PCT_COLUMN].clone(), Accent),
        ];
        let multiple = row.models().len() > 1;
        let groups = [costs, usage, times];
        const GROUP_GAPS: usize = 4;
        const IDENTITY: usize = 2;
        let fixed = IDENTITY + groups.iter().map(|group| group.len()).sum::<usize>() + 1;
        const GRID_WIDTH: usize = 80;
        let grid = matches!(placement, Placement::Below) && self.width >= GRID_WIDTH;
        let spacious = !grid && height >= fixed + needed + GROUP_GAPS;
        let margin = usize::from(spacious && self.width >= MIN_PANEL);
        let width = self.width - margin * 2;
        let mut lines = vec![
            vec![(cells[TITLE_COLUMN].clone(), Bold)],
            pair(&cells[AGENT], id, Agent, Muted, width),
        ];
        let field_width = if grid { (width - GAP * 2) / 3 } else { width };
        for group in groups {
            if spacious {
                lines.push(vec![]);
            }
            let mut fields = Vec::new();
            for (label, value, role) in group {
                let style = if matches!(role, Action) {
                    Action
                } else {
                    Muted
                };
                let field = if matches!(role, Action) && row.subagents == 0 {
                    pair("Subagents", "0".into(), Muted, Text, field_width)
                } else {
                    pair(label, value, style, role, field_width)
                };
                if grid {
                    if !fields.is_empty() {
                        fields.push((" ".repeat(GAP), Text));
                    }
                    fields.extend(pad(field, field_width, 0));
                } else {
                    lines.push(field);
                }
            }
            if grid {
                lines.push(fields);
            }
        }
        if spacious {
            lines.push(vec![]);
        }
        lines.push(if multiple {
            vec![("Model breakdown".into(), Bold)]
        } else {
            vec![]
        });
        let slots = height.saturating_sub(lines.len()).min(MAX_MODELS);
        let mut models = model_fields(row, width, Layout::Preview);
        if models.len() > slots && slots > 0 {
            let hidden = models.len() - slots + 1;
            models.truncate(slots - 1);
            models.push(vec![(format!("+{hidden} more  Enter Details"), Muted)]);
        }
        models.resize(slots, Vec::new());
        lines.extend(models);
        lines.truncate(height);
        lines
            .into_iter()
            .map(|parts| pad(parts, width, margin))
            .collect()
    }
}

const MAX_MODELS: usize = 4;
const MIN_PANEL: usize = 32;
type Line = Vec<(String, Emphasis)>;

/// A stacked inspector reserves a stable page size across selections.
pub enum Placement {
    Beside,
    Below,
}

#[derive(Clone, Copy)]
pub enum Emphasis {
    Text,
    Muted,
    Bold,
    Agent,
    Action,
    Accent,
    Track,
}

fn pair(label: &str, value: String, left: Emphasis, right: Emphasis, width: usize) -> Line {
    let available = width.saturating_sub(value.width() + GAP);
    let label = if available == 0 {
        String::new()
    } else {
        shorten(label.into(), available)
    };
    let gap = width.saturating_sub(label.width() + value.width());
    vec![
        (label, left),
        (" ".repeat(gap), Emphasis::Text),
        (value, right),
    ]
}

fn pad(parts: Line, width: usize, margin: usize) -> Line {
    let mut line = Vec::new();
    let mut remaining = width;
    if margin > 0 {
        line.push((" ".repeat(margin), Emphasis::Text));
    }
    for (text, style) in parts {
        if remaining == 0 {
            break;
        }
        let text = shorten(text, remaining);
        remaining -= text.width();
        line.push((text, style));
    }
    line.push((" ".repeat(remaining + margin), Emphasis::Text));
    line
}

pub(super) fn shorten(field: String, width: usize) -> String {
    if width > 0 && field.width() > width {
        format!("{}…", clip(&field, width - 1))
    } else {
        field
    }
}

#[derive(Clone, Copy)]
enum Layout {
    Preview,
    Full,
}

/// Use the aggregate's ordering and retain the distinction between free and unknown.
fn model_fields(row: &Row, width: usize, layout: Layout) -> Vec<Line> {
    use Emphasis::*;
    let models = row.models();
    match models {
        [] => return vec![single_model("-".into(), width, layout)],
        [usage] => {
            let mut name = super::sanitize_pretty_title(&usage.model);
            let suffix = match usage.known_cost() {
                None => "  -",
                Some(_) if usage.is_unpriced => "  (partial)",
                Some(_) => "",
            };
            if matches!(layout, Layout::Preview) {
                name = shorten(name, width.saturating_sub("Model  ".len() + suffix.width()));
            }
            return vec![single_model(format!("{name}{suffix}"), width, layout)];
        }
        _ => {}
    }
    let costs: Vec<_> = models
        .iter()
        .map(|usage| {
            let Some(cost) = usage.known_cost() else {
                return "-".to_owned();
            };
            let prefix = if usage.is_unpriced { "≥" } else { "" };
            let amount = match layout {
                Layout::Preview => super::watch_usd(cost),
                Layout::Full => super::fmt_usd(cost),
            };
            format!("{prefix}{amount}")
        })
        .collect();
    let money = costs.iter().map(|cost| cost.width()).max().unwrap_or(0);
    let peak = match layout {
        Layout::Preview => row.total_cost(),
        Layout::Full => models[0].cost,
    };
    const BAR_WIDTH: usize = 12;
    const MIN_NAME: usize = 8;
    const MONEY_WIDTH: usize = 9;
    let money = if matches!(layout, Layout::Preview) && width >= MIN_PANEL {
        money.max(MONEY_WIDTH)
    } else {
        money
    };
    let gap = if matches!(layout, Layout::Preview) {
        1
    } else {
        GAP
    };
    let space = width.saturating_sub(money + gap);
    let share_width = "100%".len() + gap;
    let show_share = space >= MIN_NAME + share_width;
    let space = space - if show_share { share_width } else { 0 };
    let bar = if matches!(layout, Layout::Preview) && space >= MIN_TITLE + gap + MIN_NAME {
        let names = models
            .iter()
            .take(MAX_MODELS)
            .map(|usage| super::sanitize_pretty_title(&usage.model).width())
            .max()
            .unwrap_or(0)
            .clamp(MIN_TITLE, space - gap - MIN_NAME);
        space - gap - names
    } else if space >= MIN_NAME + gap + BAR_WIDTH {
        const PREFERRED_NAME: usize = 13;
        space
            .saturating_sub(PREFERRED_NAME + GAP)
            .clamp(MIN_NAME, BAR_WIDTH)
    } else {
        0
    };
    let name_width = space.saturating_sub(if bar > 0 { bar + gap } else { 0 });
    let mut lines = Vec::new();
    for (usage, cost) in models.iter().zip(costs) {
        let mut name = super::sanitize_pretty_title(&usage.model);
        if matches!(layout, Layout::Preview) {
            name = shorten(name, name_width);
        } else if name.width() > name_width {
            lines.push(vec![(name, Agent)]);
            name = String::new();
        }
        let filled = if peak > 0.0 {
            (usage.cost / peak * bar as f64).round() as usize
        } else {
            0
        };
        let padding = name_width.saturating_sub(name.width());
        let share = if show_share {
            const PERCENT: f64 = 100.0;
            let label = if row.total_cost() > 0.0 && usage.known_cost().is_some() {
                format!("{:.0}%", usage.cost / row.total_cost() * PERCENT)
            } else {
                "-".to_owned()
            };
            format!("{label:>share_width$}")
        } else {
            String::new()
        };
        let mut parts = vec![(format!("{name}{}", " ".repeat(padding)), Agent)];
        if bar > 0 {
            parts.push((" ".repeat(gap), Text));
            parts.push(("█".repeat(filled.min(bar)), Agent));
            let remainder = if matches!(layout, Layout::Preview) {
                "░"
            } else {
                " "
            };
            parts.push((remainder.repeat(bar.saturating_sub(filled)), Track));
        }
        let cost = format!("{}{cost:>money$}", " ".repeat(gap));
        match layout {
            Layout::Preview => parts.extend([(cost, Agent), (share, Muted)]),
            Layout::Full => parts.extend([(share, Agent), (cost, Agent)]),
        }
        lines.push(parts);
    }
    lines
}

fn single_model(value: String, width: usize, layout: Layout) -> Line {
    match layout {
        Layout::Preview => pair("Model", value, Emphasis::Muted, Emphasis::Text, width),
        Layout::Full => vec![(format!("Model  {value}"), Emphasis::Agent)],
    }
}

fn detail_fields(inspector: &Inspector<'_>) -> Vec<(String, bool)> {
    let Inspector {
        row,
        offset,
        width,
        parent,
    } = *inspector;
    let cells = session_cells(row, Some(offset));
    let id = super::sanitize_pretty_title(&row.key.id);
    let money = cells[TOTAL_COLUMN]
        .width()
        .max(cells[MAIN].width())
        .max(cells[SUBAGENT_COST].width());
    let updated = format!("{}  ({})", cells[UPDATED_COLUMN], cells[DURATION_COLUMN]);
    let cost_label = if width >= "Subagent cost".len() + GAP + money {
        "Subagent cost"
    } else {
        "Subagent"
    };
    let label_width = cost_label.len() + GAP;
    let mut fields = vec![
        (cells[TITLE_COLUMN].clone(), false),
        (format!("{}  {id}", cells[AGENT]), true),
        (format!("Started  {}", cells[STARTED]), false),
        (format!("Updated  {updated}"), false),
        (
            format!("{:<label_width$}{:>money$}", "Total", cells[TOTAL_COLUMN]),
            true,
        ),
    ];
    if let Some(launcher) = &row.launcher {
        let name = super::agent_name(launcher.key.agent);
        let title = super::sanitize_pretty_title(&launcher.title);
        fields.insert(
            2,
            (
                shorten(format!("Launched by  {name}  {title}"), width),
                false,
            ),
        );
    }
    if let Some(source) = row.source {
        fields.insert(2, (format!("Source: {source}"), false));
    }
    if let Some(parent) = parent {
        fields.push((
            format!("Share of subagent cost  {}", subagent_share(row, parent)),
            true,
        ));
        fields.push((String::new(), false));
    } else {
        fields.push((
            format!("{:<label_width$}{:>money$}", "Main", cells[MAIN]),
            true,
        ));
        fields.push((
            format!("{cost_label:<label_width$}{:>money$}", cells[SUBAGENT_COST]),
            true,
        ));
        if row.subagents > 0 {
            let cue = format!("{} →", row.subagents);
            fields.push((format!("Subagents  {cue}"), true));
        } else {
            fields.push((String::new(), false));
        }
    }
    if row.models().len() > 1 {
        fields.push(("Model breakdown".into(), false));
    }
    fields.push((String::new(), false));
    fields.extend(
        model_fields(row, width, Layout::Full)
            .into_iter()
            .map(|line| (line.into_iter().map(|(text, _)| text).collect(), true)),
    );
    fields.push((String::new(), false));
    let tokens =
        [row.input_tokens, row.cache_tokens, row.output_tokens].map(|value| value.to_string());
    let size = tokens.iter().map(String::len).max().unwrap_or(0);
    for (label, value) in ["Input", "Cache", "Output"].into_iter().zip(tokens) {
        fields.push((format!("{label:<9}{value:>size$}"), false));
    }
    fields.push((
        format!(
            "Cache hit  {:>size$}",
            cells[super::CACHE_PCT_COLUMN],
            size = size.saturating_sub(2)
        ),
        false,
    ));
    fields
}

/// Return the selected session's details in terminal-width lines.
pub fn watch_details(row: &Row, offset: FixedOffset, width: usize) -> Vec<String> {
    detail_lines(row, offset, width, |line, _| line)
}

/// Preserve each field's emphasis when wrapping full details.
pub fn detail_lines(
    row: &Row,
    offset: FixedOffset,
    width: usize,
    paint: impl Fn(String, bool) -> String,
) -> Vec<String> {
    Inspector::root(row, offset, width).full(paint)
}

impl Inspector<'_> {
    pub fn full(&self, paint: impl Fn(String, bool) -> String) -> Vec<String> {
        wrap_fields(detail_fields(self), self.width, paint)
    }
}

fn wrap_fields(
    fields: Vec<(String, bool)>,
    width: usize,
    paint: impl Fn(String, bool) -> String,
) -> Vec<String> {
    let mut lines = Vec::new();
    for (field, agent) in fields {
        let mut rest = field.as_str();
        while rest.width() > width {
            let part = clip(rest, width);
            if part.is_empty() {
                break;
            }
            lines.push(paint(part.to_owned(), agent));
            rest = &rest[part.len()..];
        }
        lines.push(paint(rest.to_owned(), agent));
    }
    lines
}
