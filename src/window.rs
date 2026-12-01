use crate::timestamps::Timestamp;
use chrono::{DateTime, Local, NaiveDate, TimeZone};

pub const DEFAULT_LIMIT: usize = 15;
const DATE_LEN: usize = 10;

/// Active time-window filter mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowMode {
    None,
    Today,
    Since(Timestamp),
    Now(Timestamp),
}

/// Parse a strict `YYYY-MM-DD` calendar date and resolve local midnight.
pub fn parse_since_date(value: &str) -> Result<Timestamp, String> {
    let bytes = value.as_bytes();
    let is_strict = bytes.len() == DATE_LEN
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit());
    let date = if is_strict {
        NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()
    } else {
        None
    }
    .ok_or_else(|| format!("invalid date `{value}`; expected YYYY-MM-DD"))?;
    let midnight = date
        .and_hms_opt(0, 0, 0)
        .ok_or_else(|| format!("cannot resolve local midnight for date `{value}`"))?;
    Local
        .from_local_datetime(&midnight)
        .earliest()
        .map(|dt| dt.fixed_offset())
        .ok_or_else(|| format!("cannot resolve local midnight for date `{value}`"))
}

/// Resolve local midnight for `now`'s calendar date in `now`'s timezone.
pub fn midnight_in_tz<Tz: TimeZone>(now: DateTime<Tz>) -> Option<Timestamp> {
    let midnight = now.date_naive().and_hms_opt(0, 0, 0)?;
    now.timezone()
        .from_local_datetime(&midnight)
        .earliest()
        .map(|dt| dt.fixed_offset())
}

/// Compute the active cutoff timestamp for `mode` at `now`.
pub fn cutoff_at(mode: &WindowMode, now: DateTime<Local>) -> Option<Timestamp> {
    match mode {
        WindowMode::None => None,
        WindowMode::Today => midnight_in_tz(now),
        WindowMode::Since(ts) | WindowMode::Now(ts) => Some(*ts),
    }
}

/// Return the effective row limit: explicit `-n`, `Some(15)` with no window, or `None` when windowed.
pub fn effective_limit(explicit_limit: Option<usize>, mode: &WindowMode) -> Option<usize> {
    explicit_limit.or(match mode {
        WindowMode::None => Some(DEFAULT_LIMIT),
        WindowMode::Today | WindowMode::Since(_) | WindowMode::Now(_) => None,
    })
}
