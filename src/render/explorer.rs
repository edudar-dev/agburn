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
const CHILD: usize = 8;
const KIDS: usize = 10;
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

fn child_share(row: &Row, parent: &Row) -> String {
    const PERCENT: f64 = 100.0;
    let subtotal = parent.child_cost();
    if subtotal == 0.0 {
        return "-".into();
    }
    let share = row.total_cost() / subtotal * PERCENT;
    format!("{share:.1}%")
}

/// Fit the parent title after the amounts so a long title cannot hide the subtotal.
pub fn child_header(parent: &Row, width: usize) -> String {
    let noun = if parent.kids == 1 {
        "child"
    } else {
        "children"
    };
    let amounts = format!(
        "  {} {noun}  CHILD {}  TOTAL {}  ",
        parent.kids,
        super::fmt_usd(parent.child_cost()),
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

/// In the child list, replace KIDS with each contribution's share of CHILD.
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
    header[TITLE_COLUMN] = "SESSION".into();
    match order {
        WatchOrder::Updated => header[UPDATED_COLUMN] = "UPDATED ↓".into(),
        WatchOrder::Total => header[TOTAL_COLUMN] = "TOTAL ↓".into(),
    }
    if parent.is_some() {
        header[KIDS] = "SHARE".into();
    }
    let mut lines = vec![header];
    lines.extend(rows.iter().map(|row| {
        let mut cells = session_cells(row, Some(offset));
        if let Some(now) = refreshed {
            if let Some(updated) = row.updated {
                let marker = if recent(Some(updated), now) {
                    "● "
                } else {
                    ""
                };
                cells[UPDATED_COLUMN] =
                    format!("{marker}{}", updated.with_timezone(&offset).format("%H:%M"));
            }
            if row.kids == 0 {
                cells[KIDS] = "·".into();
            }
        }
        if let Some(parent) = parent {
            cells[KIDS] = child_share(row, parent);
        }
        cells
    }));
    let mut widths = [0; super::PRETTY_COLUMNS];
    let mut remaining = width;
    let columns = if parent.is_some() {
        [TOTAL_COLUMN, KIDS, AGENT, UPDATED_COLUMN, DURATION_COLUMN]
    } else {
        [TOTAL_COLUMN, AGENT, UPDATED_COLUMN, DURATION_COLUMN, KIDS]
    };
    for column in columns {
        let needed = lines
            .iter()
            .map(|line| line[column].width())
            .max()
            .unwrap_or(0);
        if refreshed.is_some()
            && width < 68
            && matches!(column, DURATION_COLUMN | KIDS)
            && parent.is_none()
        {
            continue;
        }
        if column == TOTAL_COLUMN || remaining >= needed + GAP + MIN_TITLE {
            widths[column] = needed;
            remaining = remaining.saturating_sub(needed + GAP);
        }
    }
    let mut out = String::new();
    for (index, line) in lines.iter().enumerate() {
        for column in [
            AGENT,
            TITLE_COLUMN,
            UPDATED_COLUMN,
            DURATION_COLUMN,
            KIDS,
            TOTAL_COLUMN,
        ] {
            let value = &line[column];
            let size = widths[column];
            if column == TITLE_COLUMN {
                if remaining == 0 {
                    continue;
                }
                let title = clip(value, remaining);
                out.push_str(title);
                out.push_str(&" ".repeat(remaining - title.width()));
            } else if size > 0 {
                if column == AGENT {
                    out.push_str(&format!("{value:<size$}"));
                } else {
                    out.push_str(&" ".repeat(size.saturating_sub(value.width())));
                    out.push_str(value);
                }
            } else {
                continue;
            }
            if column != TOTAL_COLUMN {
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
    let start = width.saturating_sub(widths[TOTAL_COLUMN]);
    WatchList {
        text: out,
        starts: (0..rows.len()).collect(),
        agent_width: widths[AGENT],
        total: start..width,
        model: 0..0,
    }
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
    inspector_lines(row, offset, width, |line, _| line.trim_end().to_owned())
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
        detail_fields(self, Layout::Preview(height))
            .into_iter()
            .map(|(field, agent)| {
                let field = shorten(field, self.width);
                let padding = self.width.saturating_sub(field.width());
                paint(format!("{field}{}", " ".repeat(padding)), agent)
            })
            .collect()
    }
}

fn preview_models(mut models: Vec<String>, slots: usize) -> Vec<String> {
    const MAX_MODELS: usize = 4;
    let slots = slots.clamp(1, MAX_MODELS);
    if models.len() > slots {
        let hidden = models.len() - slots + 1;
        models.truncate(slots - 1);
        models.push(format!("+{hidden} more  Enter details"));
    }

    models
}

fn shorten(field: String, width: usize) -> String {
    if width > 0 && field.width() > width {
        format!("{}…", clip(&field, width - 1))
    } else {
        field
    }
}

#[derive(Clone, Copy)]
enum Layout {
    Preview(usize),
    Full,
}

/// Use the aggregate's ordering and retain the distinction between free and unknown.
fn model_fields(row: &Row, width: usize, layout: Layout) -> Vec<String> {
    let models = row.models();
    match models {
        [] => return vec!["Model  -".into()],
        [usage] => {
            let mut name = super::sanitize_pretty_title(&usage.model);
            let suffix = match usage.known_cost() {
                None => "  -",
                Some(_) if usage.is_unpriced => "  (partial)",
                Some(_) => "",
            };
            let label = "Model  ";
            if matches!(layout, Layout::Preview(_)) {
                name = shorten(name, width.saturating_sub(label.len() + suffix.width()));
            }
            return vec![format!("{label}{name}{suffix}")];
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
            format!("{prefix}{}", super::fmt_usd(cost))
        })
        .collect();
    let money = costs.iter().map(|cost| cost.width()).max().unwrap_or(0);
    let peak = models[0].cost;
    const BAR_WIDTH: usize = 12;
    const MIN_NAME: usize = 8;
    const SHARE: usize = "100%".len() + GAP;
    let space = width.saturating_sub(money + GAP);
    let show_share = space >= MIN_NAME + SHARE;
    let space = space - if show_share { SHARE } else { 0 };
    let bar = if space >= MIN_NAME + GAP + BAR_WIDTH {
        const PREFERRED_NAME: usize = 13;
        space
            .saturating_sub(PREFERRED_NAME + GAP)
            .clamp(MIN_NAME, BAR_WIDTH)
    } else {
        0
    };
    let name_width = space.saturating_sub(if bar > 0 { bar + GAP } else { 0 });
    let mut lines = Vec::new();
    for (usage, cost) in models.iter().zip(costs) {
        let mut name = super::sanitize_pretty_title(&usage.model);
        if matches!(layout, Layout::Preview(_)) {
            name = shorten(name, name_width);
        } else if name.width() > name_width {
            lines.push(name);
            name = String::new();
        }
        let filled = if peak > 0.0 {
            (usage.cost / peak * bar as f64).round() as usize
        } else {
            0
        };
        let padding = name_width.saturating_sub(name.width());
        let blocks = if bar > 0 {
            format!("  {:<bar$}", "█".repeat(filled))
        } else {
            String::new()
        };
        let share = if show_share {
            const PERCENT: f64 = 100.0;
            let label = if row.total_cost() > 0.0 && usage.known_cost().is_some() {
                format!("{:.0}%", usage.cost / row.total_cost() * PERCENT)
            } else {
                "-".to_owned()
            };
            format!("{label:>SHARE$}")
        } else {
            String::new()
        };
        let figures = if matches!(layout, Layout::Preview(_)) {
            format!("  {cost:>money$}{share}")
        } else {
            format!("{share}  {cost:>money$}")
        };
        lines.push(format!("{name}{}{blocks}{figures}", " ".repeat(padding)));
    }
    lines
}

fn detail_fields(inspector: &Inspector<'_>, layout: Layout) -> Vec<(String, bool)> {
    let Inspector {
        row,
        offset,
        width,
        parent,
    } = *inspector;
    let cells = session_cells(row, Some(offset));
    let id = super::sanitize_pretty_title(&row.key.id);
    let id = if matches!(layout, Layout::Preview(_)) {
        format!("#{id}")
    } else {
        id
    };
    let money = cells[TOTAL_COLUMN]
        .width()
        .max(cells[MAIN].width())
        .max(cells[CHILD].width());
    let money = match layout {
        Layout::Preview(_) => width.saturating_sub("Total    ".len()).max(money),
        Layout::Full => money,
    };
    let values =
        [row.input_tokens, row.cache_tokens, row.output_tokens].map(|value| match layout {
            Layout::Preview(_) => super::fmt_tokens(value),
            Layout::Full => value.to_string(),
        });
    let tokens = values.iter().map(String::len).max().unwrap_or(0);
    let tokens = match layout {
        Layout::Preview(_) => width.saturating_sub("Input    ".len()).max(tokens),
        Layout::Full => tokens,
    };
    let mut fields = vec![
        (cells[TITLE_COLUMN].clone(), false),
        (format!("{}  {id}", cells[AGENT]), true),
    ];
    let time_width = match layout {
        Layout::Preview(_) => width.saturating_sub("Started  ".len()),
        Layout::Full => 0,
    };
    let updated = format!("{}  ({})", cells[UPDATED_COLUMN], cells[DURATION_COLUMN]);
    let times = [
        (format!("Started  {:>time_width$}", cells[STARTED]), false),
        (format!("Updated  {updated:>time_width$}"), false),
    ];
    if matches!(layout, Layout::Full) {
        fields.extend(times.clone());
    }
    if parent.is_some() || matches!(layout, Layout::Full) {
        fields.push((format!("Total    {:>money$}", cells[TOTAL_COLUMN]), true));
    }
    if let Some(parent) = parent {
        fields.push((
            format!("Share of CHILD  {}", child_share(row, parent)),
            true,
        ));
        fields.push((String::new(), false));
    } else {
        fields.push((format!("Main     {:>money$}", cells[MAIN]), true));
        fields.push((format!("Child    {:>money$}", cells[CHILD]), true));
        if row.kids > 0 {
            let cue = format!("{} →", row.kids);
            let size = if matches!(layout, Layout::Preview(_)) {
                width.saturating_sub("Subagents  ".len())
            } else {
                0
            };
            fields.push((format!("Subagents  {cue:>size$}"), true));
        } else {
            fields.push((String::new(), false));
        }
    }
    let usage = [
        format!("Input    {:>tokens$}", values[0]),
        format!("Cache    {:>tokens$}", values[1]),
        format!("Output   {:>tokens$}", values[2]),
        format!(
            "Cache hit  {:>size$}",
            cells[super::CACHE_PCT_COLUMN],
            size = tokens.saturating_sub(2)
        ),
    ];
    if matches!(layout, Layout::Preview(_)) {
        fields.extend(usage[..3].iter().cloned().map(|line| (line, false)));
        fields.extend(times);
        fields.push((usage[3].clone(), false));
    }
    let models = model_fields(row, width, layout);
    if row.models().len() > 1 {
        fields.push(("Model breakdown".into(), false));
    }
    match layout {
        Layout::Preview(height) => {
            let slots = height.saturating_sub(fields.len());
            let slots = slots.max(1);
            fields.extend(
                preview_models(models, slots)
                    .into_iter()
                    .map(|line| (line, true)),
            );
        }
        Layout::Full => {
            fields.push((String::new(), false));
            fields.extend(models.into_iter().map(|line| (line, true)));
            fields.push((String::new(), false));
            fields.extend(usage.map(|line| (line, false)));
        }
    }
    if let Layout::Preview(height) = layout {
        fields.truncate(height);
    }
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
        wrap_fields(detail_fields(self, Layout::Full), self.width, paint)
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

#[test]
fn recency_uses_the_report_clock_and_rejects_future_activity() {
    let now = chrono::DateTime::parse_from_rfc3339("2025-01-01T12:00:00Z").unwrap();
    let cutoff = now - chrono::TimeDelta::minutes(5);
    let tick = chrono::TimeDelta::seconds(1);
    assert!(recent(Some(cutoff), now));
    assert!(!recent(Some(cutoff - tick), now));
    assert!(!recent(Some(now + tick), now));
    assert!(!recent(None, now));
}
