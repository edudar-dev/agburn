use agburn::watch::{OutputFormat, WatchConfig, run_watch};
use agburn::window::{WindowMode, cutoff_at};
use chrono::{DateTime, Local, TimeZone};
use std::cell::Cell;
use std::io::{self, Write};

fn local_dt(year: i32, month: u32, day: u32, hour: u32, min: u32, sec: u32) -> DateTime<Local> {
    Local
        .with_ymd_and_hms(year, month, day, hour, min, sec)
        .earliest()
        .expect("valid local datetime")
}

fn pretty_config(is_tty: bool, now_anchored: bool, launched: DateTime<Local>) -> WatchConfig {
    WatchConfig {
        format: OutputFormat::Pretty,
        show_pct: false,
        interval_secs: 3,
        is_tty,
        now_anchored,
        launched,
    }
}

#[test]
fn tty_pretty_watch_manages_alt_screen_clears_and_prints_stopped() {
    let launched = local_dt(2026, 11, 30, 12, 0, 0);
    let mut refreshes = 0;
    let mut intervals = Vec::new();
    let mut out = Vec::new();
    let mut err = Vec::new();

    run_watch(
        &pretty_config(true, false, launched),
        || launched,
        |_, include_header| {
            assert_eq!(include_header, refreshes == 0);
            refreshes += 1;
            Ok(format!("ROW-{refreshes}\n"))
        },
        |secs| {
            intervals.push(secs);
            intervals.len() < 2
        },
        &mut out,
        &mut err,
    )
    .unwrap();

    assert!(err.is_empty());
    assert_eq!(intervals, vec![3, 3]);
    let text = String::from_utf8(out).unwrap();
    assert!(text.starts_with("\x1b[?1049h\x1b[H\x1b[2J\x1b[3Jlast refreshed: 12:00:00 "));
    assert_eq!(text.matches("\x1b[H\x1b[2J\x1b[3J").count(), 2);
    assert!(text.contains("| every 3s — Ctrl+C to stop\nROW-1\n"));
    assert!(text.contains("ROW-2\n\x1b[?1049lStopped.\n"));
}

#[test]
fn non_tty_pretty_watch_skips_escape_sequences_and_prints_stopped() {
    let launched = local_dt(2026, 11, 30, 12, 0, 0);
    let mut out = Vec::new();
    let mut err = Vec::new();

    run_watch(
        &pretty_config(false, false, launched),
        || launched,
        |_, _| Ok("ROW-1\n".into()),
        |_| false,
        &mut out,
        &mut err,
    )
    .unwrap();

    let text = String::from_utf8(out).unwrap();
    assert!(!text.contains("Refreshing"));
    assert!(!text.contains("\x1b[?1049h"));
    assert!(!text.contains("\x1b[H\x1b[2J\x1b[3J"));
    assert!(!text.contains("\x1b[?1049l"));
    assert!(text.contains("last refreshed: 12:00:00 "));
    assert!(text.ends_with("ROW-1\nStopped.\n"));
}

#[test]
fn csv_watch_recovers_from_pricing_errors_and_emits_header_once_on_first_success() {
    let launched = local_dt(2026, 11, 30, 12, 0, 0);
    let config = WatchConfig {
        format: OutputFormat::Csv,
        show_pct: false,
        interval_secs: 5,
        is_tty: false,
        now_anchored: false,
        launched,
    };
    let step = Cell::new(0usize);
    let mut out = Vec::new();
    let mut err = Vec::new();

    run_watch(
        &config,
        || launched,
        |_, include_header| {
            let current = step.get() + 1;
            step.set(current);
            match current {
                1 => Err("pricing down 1".into()),
                2 => Ok(if include_header {
                    "id,cost\ns1,1\n".into()
                } else {
                    "s1,1\n".into()
                }),
                3 => Err("pricing down 2".into()),
                4 => Ok(if include_header {
                    "id,cost\ns1,2\n".into()
                } else {
                    "s1,2\n".into()
                }),
                _ => unreachable!(),
            }
        },
        |_| step.get() < 4,
        &mut out,
        &mut err,
    )
    .unwrap();

    let stdout = String::from_utf8(out).unwrap();
    let stderr = String::from_utf8(err).unwrap();
    assert_eq!(stdout, "id,cost\ns1,1\ns1,2\n");
    assert_eq!(stderr, "agburn: pricing down 1\nagburn: pricing down 2\n");
    assert!(!stdout.contains("Stopped."));
}

#[test]
fn today_rolls_over_at_midnight_while_now_stays_anchored() {
    let day1 = local_dt(2026, 11, 30, 23, 59, 50);
    let day2 = local_dt(2026, 12, 1, 0, 0, 10);

    let idx = Cell::new(0usize);
    let mut today_cutoffs = Vec::new();
    let mut out = Vec::new();
    let mut err = Vec::new();
    run_watch(
        &pretty_config(false, false, day1),
        || {
            let i = idx.get();
            idx.set(i + 1);
            [day1, day2][i]
        },
        |now, _| {
            today_cutoffs.push(cutoff_at(&WindowMode::Today, now).unwrap());
            Ok(String::new())
        },
        |_| idx.get() < 2,
        &mut out,
        &mut err,
    )
    .unwrap();
    assert_ne!(today_cutoffs[0], today_cutoffs[1]);
    assert_eq!(today_cutoffs[0].date_naive(), day1.date_naive());
    assert_eq!(today_cutoffs[1].date_naive(), day2.date_naive());

    let anchored = WindowMode::Now(day1.fixed_offset());
    let idx = Cell::new(0usize);
    let mut anchored_cutoffs = Vec::new();
    let mut anchored_out = Vec::new();
    run_watch(
        &pretty_config(false, true, day1),
        || {
            let i = idx.get();
            idx.set(i + 1);
            [day1, day2][i]
        },
        |now, _| {
            anchored_cutoffs.push(cutoff_at(&anchored, now).unwrap());
            Ok(String::new())
        },
        |_| idx.get() < 2,
        &mut anchored_out,
        &mut err,
    )
    .unwrap();
    assert_eq!(
        anchored_cutoffs,
        vec![day1.fixed_offset(), day1.fixed_offset()]
    );
    let text = String::from_utf8(anchored_out).unwrap();
    assert!(text.contains("(since 23:59:50)"));
}

#[test]
fn broken_pipe_restores_alt_screen_and_returns_ok() {
    struct FailAfterEnter {
        writes: Vec<Vec<u8>>,
        fail_next: bool,
    }
    impl Write for FailAfterEnter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.writes.push(buf.to_vec());
            if self.fail_next && buf != b"\x1b[?1049l" {
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed"));
            }
            if buf == b"\x1b[?1049h" {
                self.fail_next = true;
            }
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let launched = local_dt(2026, 11, 30, 12, 0, 0);
    let mut out = FailAfterEnter {
        writes: Vec::new(),
        fail_next: false,
    };
    let mut err = Vec::new();
    run_watch(
        &pretty_config(true, false, launched),
        || launched,
        |_, _| Ok("ROW\n".into()),
        |_| true,
        &mut out,
        &mut err,
    )
    .unwrap();

    assert_eq!(out.writes.first().unwrap(), b"\x1b[?1049h");
    assert_eq!(out.writes.last().unwrap(), b"\x1b[?1049l");
}
