use chrono::{DateTime, FixedOffset, NaiveDate, NaiveTime, TimeZone, Timelike};

pub type Timestamp = DateTime<FixedOffset>;

const MICROSECOND_DIGITS: usize = 6;
const FIRST_CALENDAR_YEAR: i32 = 1;
const CALENDAR_DATE_LENGTH: usize = 10;

/// Parse provider ISO calendar timestamps, preserving explicit offsets or using UTC.
///
/// Accepts date-only values and hour, minute or second precision with `T` or space
/// separators. Fractions are truncated/padded to microseconds. Invalid values return
/// `None`; callers handle absent values and non-string records before parsing.
/// Numeric offsets use `+/-HH:MM[:SS]`; fractional offsets are unsupported.
pub fn parse_timestamp(value: &str) -> Option<DateTime<FixedOffset>> {
    let value = value.trim();
    if !value.is_ascii() || value.len() < CALENDAR_DATE_LENGTH {
        return None;
    }
    let date = parse_date(&value[..CALENDAR_DATE_LENGTH])?;
    let midnight = NaiveTime::MIN;
    let utc = FixedOffset::east_opt(0)?;
    if value.len() == CALENDAR_DATE_LENGTH {
        return utc.from_local_datetime(&date.and_time(midnight)).single();
    }
    if !matches!(value.as_bytes()[CALENDAR_DATE_LENGTH], b'T' | b' ') {
        return None;
    }
    let time_and_offset = &value[CALENDAR_DATE_LENGTH + 1..];
    let (time, offset) = if let Some(time) = time_and_offset.strip_suffix('Z') {
        (time, utc)
    } else if let Some(index) = time_and_offset.find(['+', '-']) {
        let (time, offset) = time_and_offset.split_at(index);
        (time, parse_offset(offset)?)
    } else {
        (time_and_offset, utc)
    };
    offset
        .from_local_datetime(&date.and_time(parse_time(time)?))
        .single()
}

fn parse_date(value: &str) -> Option<NaiveDate> {
    let mut parts = value.split('-');
    let year = parse_digits(parts.next()?, 4)? as i32;
    let month = parse_digits(parts.next()?, 2)?;
    let day = parse_digits(parts.next()?, 2)?;
    if year < FIRST_CALENDAR_YEAR || parts.next().is_some() {
        return None;
    }
    NaiveDate::from_ymd_opt(year, month, day)
}

fn parse_time(value: &str) -> Option<NaiveTime> {
    let (clock, fraction) = value.split_once('.').unwrap_or((value, "0"));
    if fraction.is_empty() || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let mut parts = clock.split(':');
    let hour = parse_digits(parts.next()?, 2)?;
    let minute = parts
        .next()
        .map(|part| parse_digits(part, 2))
        .unwrap_or(Some(0))?;
    let second = parts
        .next()
        .map(|part| parse_digits(part, 2))
        .unwrap_or(Some(0))?;
    if parts.next().is_some() {
        return None;
    }
    let kept_digits = fraction.len().min(MICROSECOND_DIGITS);
    let micros = fraction[..kept_digits].parse::<u32>().ok()?
        * 10_u32.pow((MICROSECOND_DIGITS - kept_digits) as u32);
    NaiveTime::from_hms_micro_opt(hour, minute, second, micros)
}

fn parse_offset(value: &str) -> Option<FixedOffset> {
    let clock = &value[1..];
    if !matches!(clock.len(), 5 | 8) || clock.contains('.') {
        return None;
    }
    let seconds = parse_time(clock)?.num_seconds_from_midnight() as i32;
    let signed_seconds = if value.starts_with('-') {
        -seconds
    } else {
        seconds
    };
    FixedOffset::east_opt(signed_seconds)
}

fn parse_digits(value: &str, width: usize) -> Option<u32> {
    if value.len() != width || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}
