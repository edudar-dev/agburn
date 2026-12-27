use super::{
    DURATION_COLUMN, Row, TITLE_COLUMN, TOTAL_COLUMN, UPDATED_COLUMN, WatchOrder, session_cells,
};
use chrono::FixedOffset;
use unicode_width::UnicodeWidthStr;

const MIN_TITLE: usize = 12;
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
    out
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
