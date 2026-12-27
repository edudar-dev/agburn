use super::{
    DURATION_COLUMN, Row, TITLE_COLUMN, TOTAL_COLUMN, UPDATED_COLUMN, WatchList, WatchOrder,
    session_cells,
};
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
    let mut header = super::PRETTY_HEADER.map(|cell| cell.trim().to_owned());
    header[TITLE_COLUMN] = "SESSION".into();
    match order {
        WatchOrder::Updated => header[UPDATED_COLUMN] = "UPDATED ↓".into(),
        WatchOrder::Total => header[TOTAL_COLUMN] = "TOTAL ↓".into(),
    }
    let mut lines = vec![header];
    lines.extend(rows.iter().map(|row| session_cells(row, Some(offset))));
    let mut widths = [0; super::PRETTY_COLUMNS];
    let mut remaining = width;
    for column in [TOTAL_COLUMN, AGENT, UPDATED_COLUMN, DURATION_COLUMN, KIDS] {
        let needed = lines
            .iter()
            .map(|line| line[column].width())
            .max()
            .unwrap_or(0);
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
                    out.push_str(&format!("{value:>size$}"));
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
    inspector_lines(row, offset, width, |line, _| line)
}

/// Decorate each field after clipping to the inspector width.
pub fn inspector_lines(
    row: &Row,
    offset: FixedOffset,
    width: usize,
    paint: impl Fn(String, bool) -> String,
) -> Vec<String> {
    detail_fields(row, offset)
        .into_iter()
        .enumerate()
        .map(|(index, field)| {
            let text = if width > 0 && field.width() > width {
                format!("{}…", clip(&field, width - 1))
            } else {
                field
            };
            paint(text, agent_field(index))
        })
        .collect()
}

fn agent_field(index: usize) -> bool {
    const IDENTITY: usize = 1;
    const COSTS: std::ops::Range<usize> = 6..9;
    index == IDENTITY || COSTS.contains(&index)
}

fn detail_fields(row: &Row, offset: FixedOffset) -> [String; 14] {
    let cells = session_cells(row, Some(offset));
    let id = super::sanitize_pretty_title(&row.key.id);
    let money = cells[TOTAL_COLUMN]
        .width()
        .max(cells[MAIN].width())
        .max(cells[CHILD].width());
    let tokens = row
        .input_tokens
        .max(row.output_tokens)
        .max(row.cache_tokens)
        .to_string()
        .len();
    [
        cells[TITLE_COLUMN].clone(),
        format!("{}  {id}", cells[AGENT]),
        String::new(),
        format!("Started  {}", cells[STARTED]),
        format!(
            "Updated  {}  ({})",
            cells[UPDATED_COLUMN], cells[DURATION_COLUMN]
        ),
        String::new(),
        format!("Total    {:>money$}", cells[TOTAL_COLUMN]),
        format!("Main     {:>money$}", cells[MAIN]),
        format!("Child    {:>money$}  ({} children)", cells[CHILD], row.kids),
        String::new(),
        format!("Input    {:>tokens$}", row.input_tokens),
        format!("Cache    {:>tokens$}", row.cache_tokens),
        format!("Output   {:>tokens$}", row.output_tokens),
        format!("Cache hit  {}", cells[super::CACHE_PCT_COLUMN]),
    ]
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
    let mut lines = Vec::new();
    for (index, field) in detail_fields(row, offset).into_iter().enumerate() {
        let mut rest = field.as_str();
        while rest.width() > width {
            let part = clip(rest, width);
            if part.is_empty() {
                break;
            }
            lines.push(paint(part.to_owned(), agent_field(index)));
            rest = &rest[part.len()..];
        }
        lines.push(paint(rest.to_owned(), agent_field(index)));
    }
    lines
}
