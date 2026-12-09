use agburn::timestamps::parse_timestamp;
use chrono::{Datelike, Timelike};

#[test]
fn parses_provider_offsets_and_preserves_the_explicit_offset() {
    for (value, seconds) in [
        ("2026-11-30T09:12:13Z", 0),
        ("2026-11-30T09:12:13+00:00", 0),
        ("2026-11-30T09:12:13+05:30", 19_800),
        ("2026-11-30T09:12:13-08:00", -28_800),
        ("2026-11-30T09:12:13+05:30:10", 19_810),
    ] {
        let timestamp = parse_timestamp(value).expect(value);
        assert_eq!(timestamp.offset().local_minus_utc(), seconds, "{value}");
        assert_eq!(
            (timestamp.hour(), timestamp.minute(), timestamp.second()),
            (9, 12, 13)
        );
    }
}

#[test]
fn naive_calendar_forms_use_utc_and_default_missing_time_parts() {
    for (value, time) in [
        ("2026-11-30", (0, 0, 0)),
        ("2026-11-30T09", (9, 0, 0)),
        ("2026-11-30 09:12", (9, 12, 0)),
        ("2026-11-30T09:12:13", (9, 12, 13)),
        (" \t2026-11-30T09:12:13Z\n", (9, 12, 13)),
    ] {
        let timestamp = parse_timestamp(value).expect(value);
        assert_eq!(
            (timestamp.year(), timestamp.month(), timestamp.day()),
            (2026, 11, 30)
        );
        assert_eq!(
            (timestamp.hour(), timestamp.minute(), timestamp.second()),
            time
        );
        assert_eq!(timestamp.offset().local_minus_utc(), 0);
    }
}

#[test]
fn fractions_are_normalized_to_microseconds_without_rounding() {
    for (value, micros) in [
        ("2026-11-30T09:12:13.5Z", 500_000),
        ("2026-11-30T09:12:13.005+05:30", 5_000),
        ("2026-11-30T09:12:13.123456", 123_456),
        ("2026-11-30T09:12:13.123456999Z", 123_456),
        ("2026-11-30T09:12:13.999999999999999Z", 999_999),
        ("2026-11-30T09.5", 500_000),
        ("2026-11-30T09:12.5", 500_000),
    ] {
        assert_eq!(
            parse_timestamp(value)
                .expect(value)
                .timestamp_subsec_micros(),
            micros,
            "{value}"
        );
    }
}

#[test]
fn values_compare_by_instant_across_offsets() {
    let utc = parse_timestamp("2026-11-30T09:12:13Z").unwrap();
    assert_eq!(utc, parse_timestamp("2026-11-30T14:42:13+05:30").unwrap());
    assert!(utc > parse_timestamp("2026-11-30T10:12:13+02:00").unwrap());
    assert!(utc < parse_timestamp("2026-11-30T08:12:13-02:00").unwrap());
}

#[test]
fn accepts_valid_calendar_boundaries() {
    for value in [
        "0001-01-01",
        "9999-12-31",
        "2024-02-29T23:59:59.999999-23:59",
    ] {
        assert!(parse_timestamp(value).is_some(), "{value}");
    }
}

#[test]
fn rejects_missing_malformed_and_invalid_calendar_or_time_values() {
    for value in [
        "",
        " \t\n",
        "null",
        "2026",
        "2026-11",
        "2026-1-01",
        "20261130",
        "0000-01-01",
        "+10000-01-01",
        "2026-02-29",
        "2026-00-01",
        "2026-13-01",
        "2026-11-00",
        "2026-11-31",
        "2026-11-30T",
        "2026-11-30Z",
        "2026-11-30T24:00:00Z",
        "2026-11-30T09:60:00Z",
        "2026-11-30T09:12:60Z",
        "2026-11-30T9:12:13Z",
        "2026-11-30T09:12:13.Z",
        "2026-11-30T09:12:13.5xZ",
        "2026-11-30T09:12:13+24:00",
        "2026-11-30T09:12:13+05:60",
        "2026-11-30T09:12:13+05:30:60",
        "2026-11-30T09:12:13+05",
        "2026-11-30T09:12:13+0530",
        "2026-11-30T09:12:13+05:30:10.5",
        "2026-11-30T09:12:13z",
        "2026-11-30T09:12:13ZZ",
        "2026-11-30T09:12:13Z trailing",
        "💥",
        "2026-11-30T💥",
    ] {
        assert!(parse_timestamp(value).is_none(), "{value}");
    }
}
