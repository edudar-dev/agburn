use agburn::timestamps::parse_timestamp;
use agburn::window::{WindowMode, cutoff_at, effective_limit, midnight_in_tz, parse_since_date};
use chrono::{DateTime, FixedOffset, Local, MappedLocalTime, NaiveDate, NaiveDateTime, TimeZone};

fn dt(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, d)
        .unwrap()
        .and_hms_opt(h, min, 0)
        .unwrap()
}

#[derive(Clone, Copy, Debug)]
struct PacificDst;

impl PacificDst {
    fn pst() -> FixedOffset {
        FixedOffset::west_opt(8 * 3600).unwrap()
    }

    fn pdt() -> FixedOffset {
        FixedOffset::west_opt(7 * 3600).unwrap()
    }
}

impl TimeZone for PacificDst {
    type Offset = FixedOffset;

    fn from_offset(_offset: &Self::Offset) -> Self {
        PacificDst
    }

    fn offset_from_local_date(&self, local: &NaiveDate) -> MappedLocalTime<Self::Offset> {
        self.offset_from_local_datetime(&local.and_hms_opt(0, 0, 0).unwrap())
    }

    fn offset_from_local_datetime(&self, local: &NaiveDateTime) -> MappedLocalTime<Self::Offset> {
        if *local >= dt(2026, 3, 8, 2, 0) && *local < dt(2026, 3, 8, 3, 0) {
            MappedLocalTime::None
        } else if *local >= dt(2026, 11, 1, 1, 0) && *local < dt(2026, 11, 1, 2, 0) {
            MappedLocalTime::Ambiguous(Self::pdt(), Self::pst())
        } else if *local < dt(2026, 3, 8, 2, 0) || *local >= dt(2026, 11, 1, 2, 0) {
            MappedLocalTime::Single(Self::pst())
        } else {
            MappedLocalTime::Single(Self::pdt())
        }
    }

    fn offset_from_utc_date(&self, utc: &NaiveDate) -> Self::Offset {
        self.offset_from_utc_datetime(&utc.and_hms_opt(0, 0, 0).unwrap())
    }

    fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> Self::Offset {
        if *utc >= dt(2026, 3, 8, 10, 0) && *utc < dt(2026, 11, 1, 9, 0) {
            Self::pdt()
        } else {
            Self::pst()
        }
    }
}

#[test]
fn parse_since_date_accepts_valid_date_and_rejects_invalid() {
    let ts = parse_since_date("2026-11-30").unwrap();
    assert_eq!(ts.naive_local(), dt(2026, 11, 30, 0, 0));
    for bad in [
        "",
        "2026-1-1",
        "2026-11-30T00:00:00",
        "2026-02-30",
        "not-a-date",
        "2026/11/30",
    ] {
        assert!(parse_since_date(bad).is_err(), "accepted {bad:?}");
    }
}

#[test]
fn effective_limit_defaults_to_fifteen_or_unlimited_when_windowed() {
    let anchor = parse_timestamp("2026-11-30T10:00:00Z").unwrap();
    assert_eq!(effective_limit(None, &WindowMode::None), Some(15));
    assert_eq!(effective_limit(Some(5), &WindowMode::None), Some(5));
    assert_eq!(effective_limit(None, &WindowMode::Today), None);
    assert_eq!(effective_limit(None, &WindowMode::Since(anchor)), None);
    assert_eq!(effective_limit(None, &WindowMode::Now(anchor)), None);
    assert_eq!(effective_limit(Some(3), &WindowMode::Today), Some(3));
}

#[test]
fn cutoff_at_recomputes_today_across_rollover_and_keeps_since_and_now_anchored() {
    let anchor = parse_timestamp("2026-11-29T15:30:00Z").unwrap();
    let day1: DateTime<Local> = Local
        .from_local_datetime(&dt(2026, 11, 30, 23, 59))
        .earliest()
        .unwrap();
    let day2: DateTime<Local> = Local
        .from_local_datetime(&dt(2026, 12, 1, 0, 5))
        .earliest()
        .unwrap();

    assert_eq!(cutoff_at(&WindowMode::None, day1), None);
    assert_eq!(cutoff_at(&WindowMode::Since(anchor), day2), Some(anchor));
    assert_eq!(cutoff_at(&WindowMode::Now(anchor), day2), Some(anchor));

    let c1 = cutoff_at(&WindowMode::Today, day1).unwrap();
    let c2 = cutoff_at(&WindowMode::Today, day2).unwrap();
    assert_eq!(c1.date_naive(), day1.date_naive());
    assert_eq!(c2.date_naive(), day2.date_naive());
    assert_ne!(c1, c2);
}

#[test]
fn midnight_in_tz_resolves_dst_transition_day_midnight_offset_r10() {
    let fall_after = PacificDst
        .from_local_datetime(&dt(2026, 11, 1, 10, 0))
        .single()
        .unwrap();
    let fall_midnight = midnight_in_tz(fall_after).unwrap();
    assert_eq!(fall_midnight.offset().local_minus_utc(), -7 * 3600);
    assert_eq!(
        fall_midnight,
        parse_timestamp("2026-11-01T00:00:00-07:00").unwrap()
    );

    let spring_after = PacificDst
        .from_local_datetime(&dt(2026, 3, 8, 10, 0))
        .single()
        .unwrap();
    let spring_midnight = midnight_in_tz(spring_after).unwrap();
    assert_eq!(spring_midnight.offset().local_minus_utc(), -8 * 3600);
    assert_eq!(
        spring_midnight,
        parse_timestamp("2026-03-08T00:00:00-08:00").unwrap()
    );
}
