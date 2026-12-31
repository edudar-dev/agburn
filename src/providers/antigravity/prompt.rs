use super::{Connection, TITLE_CHARS, starts::value};

/// Step 14 contains the original user text at field 19.2, separate from the
/// metadata attached to the transcript. Never substitute a later question.
pub(super) fn title(db: &Connection) -> Option<String> {
    let payload: Vec<u8> = db
        .query_row(
            "SELECT step_payload FROM steps WHERE step_type = 14 ORDER BY idx LIMIT 1",
            [],
            |row| row.get(0),
        )
        .ok()?;
    let input = value(&payload, 19)?;
    let text = std::str::from_utf8(value(input, 2)?).ok()?.trim_start();
    let mut text = text.strip_prefix("<USER_REQUEST>").unwrap_or(text);
    for marker in [
        "</USER_REQUEST>",
        "<ADDITIONAL_METADATA>",
        "<USER_SETTINGS_CHANGE>",
    ] {
        if let Some((before, _)) = text.split_once(marker) {
            text = before;
        }
    }
    let mut title = String::new();
    let mut remaining = TITLE_CHARS;
    for word in text.split_whitespace() {
        if !title.is_empty() {
            if remaining <= 1 {
                break;
            }
            title.push(' ');
            remaining -= 1;
        }
        for ch in word.chars().take(remaining) {
            title.push(ch);
            remaining -= 1;
        }
        if remaining == 0 {
            break;
        }
    }
    (!title.is_empty()).then_some(title)
}
