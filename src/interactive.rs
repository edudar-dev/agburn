use super::{CliOptions, INTERRUPTED, PricingError, collect_rows};
use agburn::{
    aggregate::Row,
    render::{render_pretty, render_pretty_by_model},
};
use chrono::{DateTime, Local};
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
    style::Print,
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::{
    io::{self, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use unicode_width::UnicodeWidthStr;

const HEADER_LINES: usize = 2;
const STATUS_LINES: usize = 1;
const INPUT_POLL: Duration = Duration::from_millis(50);
const FRAME_INTERVAL: Duration = Duration::from_millis(150);
const REFRESH_LABEL: &str = "Refreshing ";
const FRAMES: [char; 4] = ['|', '/', '-', '\\'];

type Report = Result<(Vec<Row>, Vec<String>), PricingError>;
type DisplayReport = Result<(Vec<Row>, Vec<String>), String>;

struct Refresh {
    cancelled: Arc<AtomicBool>,
    worker: JoinHandle<Report>,
}

impl Refresh {
    fn start(mut opts: CliOptions, now: DateTime<Local>) -> io::Result<Self> {
        // Codex needs unified pricing even when the initial view hides models.
        opts.by_model = true;
        let cancelled = Arc::new(AtomicBool::new(false));
        let request = cancelled.clone();
        let worker =
            thread::Builder::new().spawn(move || collect_rows(&opts, now, Some(&request)))?;
        Ok(Self { cancelled, worker })
    }

    fn finish(self) -> io::Result<DisplayReport> {
        match self
            .worker
            .join()
            .map_err(|_| io::Error::other("refresh worker panicked"))?
        {
            Err(PricingError::Cleanup(error)) => Err(io::Error::other(error)),
            report => Ok(report.map_err(String::from)),
        }
    }
}

struct View {
    rows: Vec<Row>,
    by_model: bool,
    by_cost: bool,
    top: usize,
    page: usize,
    message: String,
    refreshed: Option<DateTime<Local>>,
}

enum Action {
    Quit,
    Refresh,
    Redraw,
    Ignore,
}

impl View {
    /// Move by display lines, including expanded model entries.
    fn scroll(&mut self, key: KeyCode) {
        self.top = match key {
            KeyCode::Up => self.top.saturating_sub(1),
            KeyCode::Down => self.top.saturating_add(1),
            KeyCode::PageUp => self.top.saturating_sub(self.page),
            KeyCode::PageDown => self.top.saturating_add(self.page),
            _ => self.top,
        };
    }

    fn key(&mut self, key: KeyEvent) -> Action {
        if key.kind == KeyEventKind::Release {
            return Action::Ignore;
        }
        match key.code {
            KeyCode::Char('q') => Action::Quit,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => Action::Quit,
            KeyCode::Char('r') => Action::Refresh,
            KeyCode::Char('s') => {
                self.by_cost = !self.by_cost;
                Action::Redraw
            }
            KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown => {
                self.scroll(key.code);
                Action::Redraw
            }
            KeyCode::Char('m') => {
                self.by_model = !self.by_model;
                Action::Redraw
            }
            _ => Action::Ignore,
        }
    }

    fn update(&mut self, report: DisplayReport, now: DateTime<Local>) {
        match report {
            Ok((rows, warnings)) => {
                self.rows = rows;
                self.refreshed = Some(now);
                self.message = warnings.join(" | ");
            }
            Err(error) => {
                // Put the diagnostic before the executable path on narrow terminals.
                let detail = error
                    .strip_prefix("pricing command ")
                    .and_then(|text| text.split_once("): "))
                    .map_or(error.as_str(), |(_, detail)| detail);
                self.message = format!("Error: {detail}");
            }
        }
    }

    fn frame(&mut self, opts: &CliOptions, indicator: Option<char>, size: (u16, u16)) -> String {
        let (width, height) = (usize::from(size.0), usize::from(size.1));
        let message = self.message.replace(char::is_control, " ");
        let notice = (!message.is_empty()).then_some(message.as_str());
        self.page =
            height.saturating_sub(STATUS_LINES + HEADER_LINES + usize::from(notice.is_some()));
        let status = match (indicator, self.refreshed) {
            (Some(cell), Some(last)) => {
                format!("{REFRESH_LABEL}{cell} {}", last.format("%H:%M:%S %Z"))
            }
            (Some(cell), None) => format!("{REFRESH_LABEL}{cell}"),
            (None, Some(last)) => last.format("%H:%M:%S %Z").to_string(),
            (None, None) => "Failed".to_owned(),
        };
        let models = if self.by_model {
            "MODEL on"
        } else {
            "MODEL off"
        };
        let render = if self.by_model {
            render_pretty_by_model
        } else {
            render_pretty
        };
        let mut ordered = std::borrow::Cow::Borrowed(self.rows.as_slice());
        if self.by_cost {
            ordered
                .to_mut()
                .sort_by(|a, b| b.total_cost().total_cmp(&a.total_cost()));
        }
        let table = match self.refreshed {
            Some(last) => render(&ordered, opts.show_pct, Some(*last.offset())),
            None if indicator.is_some() => "Loading sessions…".to_owned(),
            None => String::new(),
        };
        let order = if self.by_cost { "cost" } else { "updated" };
        let status =
            format!("{status} | m {models} | s {order} | ↑↓ PgUp/Dn | r refresh | q/Ctrl+C quit");
        let mut lines = table.lines();
        let header = lines.by_ref().take(HEADER_LINES).collect::<Vec<_>>();
        self.top = self
            .top
            .min(lines.clone().count().saturating_sub(self.page));
        std::iter::once(status.as_str())
            .chain(notice)
            .chain(header)
            .chain(lines.skip(self.top))
            .take(height)
            .map(|line| clip(line, width))
            .collect::<Vec<_>>()
            .join("\r\n")
    }

    fn draw(&mut self, opts: &CliOptions, indicator: Option<char>) -> io::Result<()> {
        let frame = self.frame(opts, indicator, terminal::size()?);
        let mut out = io::stdout().lock();
        execute!(out, MoveTo(0, 0), Clear(ClearType::All))?;
        out.write_all(frame.as_bytes())?;
        out.flush()
    }
}

/// Update just the indicator, leaving the viewport and table untouched.
fn draw_indicator(cell: char) -> io::Result<()> {
    let column = REFRESH_LABEL.len() as u16;
    let (width, height) = terminal::size()?;
    if width > column && height > 0 {
        execute!(io::stdout(), MoveTo(column, 0), Print(cell))?;
    }
    Ok(())
}

/// Stop at a character boundary before the terminal would wrap.
fn clip(line: &str, columns: usize) -> &str {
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

pub(super) fn run(opts: CliOptions) -> io::Result<()> {
    with_terminal(|| watch(opts))
}

fn with_terminal(run: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    terminal::enable_raw_mode()?;
    let result = execute!(io::stdout(), EnterAlternateScreen, Hide).and_then(|()| run());
    let screen = execute!(io::stdout(), Show, LeaveAlternateScreen);
    let mode = terminal::disable_raw_mode();
    result.and(screen).and(mode)
}

enum Collection {
    Due,
    Running(Refresh, Instant),
    Waiting(Instant),
}

impl Collection {
    /// Return the indicator cell for the current refresh, if any.
    fn indicator(&self, now: Instant) -> Option<char> {
        let Self::Running(_, start) = self else {
            return None;
        };
        let frame = now.duration_since(*start).as_millis() / FRAME_INTERVAL.as_millis();
        Some(FRAMES[(frame % FRAMES.len() as u128) as usize])
    }

    fn request(&mut self) {
        if matches!(self, Self::Waiting(_)) {
            *self = Self::Due;
        }
    }

    fn due(&self, now: Instant, interval: Duration) -> bool {
        match self {
            Self::Due => true,
            Self::Waiting(last) => now.duration_since(*last) >= interval,
            Self::Running(..) => false,
        }
    }

    fn finish(&mut self, now: Instant) -> io::Result<DisplayReport> {
        let Self::Running(active, _) = std::mem::replace(self, Self::Waiting(now)) else {
            return Err(io::Error::other("no active refresh"));
        };
        active.finish()
    }
}

fn watch(opts: CliOptions) -> io::Result<()> {
    let mut view = View {
        rows: Vec::new(),
        by_model: opts.by_model,
        by_cost: false,
        top: 0,
        page: 0,
        message: String::new(),
        refreshed: None,
    };
    let mut collection = Collection::Due;
    let result = event_loop(opts, &mut view, &mut collection, Instant::now);
    if let Collection::Running(active, _) = collection {
        active.cancelled.store(true, Ordering::Release);
        // The view is closing, so only cleanup failure matters here.
        let _ = active.finish()?;
    }
    result
}

fn event_loop(
    opts: CliOptions,
    view: &mut View,
    collection: &mut Collection,
    clock: impl Fn() -> Instant,
) -> io::Result<()> {
    let interval = Duration::from_secs(opts.interval_secs);
    let mut redraw = false;
    let mut previous = None;
    while !INTERRUPTED.load(Ordering::Acquire) {
        let now = clock();
        if matches!(collection, Collection::Running(active, _) if active.worker.is_finished()) {
            view.update(collection.finish(now)?, Local::now());
            redraw = true;
        }
        if collection.due(now, interval) {
            *collection = Collection::Running(Refresh::start(opts, Local::now())?, now);
            // Keep the notice row with a cached table so retrying cannot shift the viewport.
            if view.refreshed.is_none() {
                view.message.clear();
            }
            redraw = true;
        }
        let indicator = collection.indicator(now);
        if redraw {
            view.draw(&opts, indicator)?;
            redraw = false;
        } else if let Some(cell) = indicator
            && indicator != previous
        {
            draw_indicator(cell)?;
        }
        previous = indicator;
        if event::poll(INPUT_POLL)? {
            let action = match event::read()? {
                Event::Key(key) => view.key(key),
                Event::Resize(..) => Action::Redraw,
                _ => Action::Ignore,
            };
            match action {
                Action::Quit => break,
                Action::Refresh => collection.request(),
                Action::Redraw => redraw = true,
                Action::Ignore => {}
            }
        }
    }
    Ok(())
}

#[cfg(all(test, unix))]
#[test]
fn restores_terminal_after_event_error() {
    use rustix::{pty, termios};
    use std::os::unix::ffi::OsStrExt;
    const CHILD: &str = "AGBURN_TERMINAL_ERROR_TEST";
    if std::env::var_os(CHILD).is_some() {
        let error = with_terminal(|| {
            assert!(terminal::is_raw_mode_enabled()?);
            Err(io::Error::other("event failed"))
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "event failed");
        return;
    }
    let master = pty::openpt(pty::OpenptFlags::RDWR | pty::OpenptFlags::NOCTTY).unwrap();
    pty::grantpt(&master).unwrap();
    pty::unlockpt(&master).unwrap();
    let name = pty::ptsname(&master, Vec::new()).unwrap();
    let slave = std::fs::File::options()
        .read(true)
        .write(true)
        .open(std::ffi::OsStr::from_bytes(name.as_bytes()))
        .unwrap();
    let raw_flags =
        termios::LocalModes::ICANON | termios::LocalModes::ECHO | termios::LocalModes::ISIG;
    let before = termios::tcgetattr(&slave).unwrap().local_modes & raw_flags;
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .env(CHILD, "1")
        .args([
            "--exact",
            "interactive::restores_terminal_after_event_error",
            "--nocapture",
        ])
        .stdin(slave.try_clone().unwrap())
        .stdout(std::process::Stdio::piped())
        .output()
        .unwrap();
    assert!(result.status.success());
    assert!(String::from_utf8_lossy(&result.stdout).contains("\x1b[?1049l"));
    assert_eq!(
        termios::tcgetattr(&slave).unwrap().local_modes & raw_flags,
        before
    );
}

#[test]
fn clipping_counts_wide_characters_and_preserves_combining_marks() {
    let width = 3;
    assert_eq!(clip("e\u{301}界x", width), "e\u{301}界");
    assert_eq!(clip("界", 1), "");
}

#[test]
fn clipping_counts_emoji_presentation_at_the_boundary() {
    let emoji_columns = 2;
    assert_eq!(clip("❤️x", emoji_columns), "❤️");
}

#[test]
fn cleanup_failure_reaches_shutdown() {
    let refresh = Refresh {
        cancelled: Arc::new(AtomicBool::new(true)),
        worker: thread::spawn(|| Err(PricingError::Cleanup("reap failed".into()))),
    };
    assert_eq!(refresh.finish().unwrap_err().to_string(), "reap failed");
}

#[test]
fn pending_refresh_animates_until_completion_without_queueing_another_run() {
    let now = Instant::now();
    let interval = Duration::from_secs(super::DEFAULT_INTERVAL_SECS);
    let (send, receive) = std::sync::mpsc::channel();
    let mut collection = Collection::Running(
        Refresh {
            cancelled: Arc::new(AtomicBool::new(false)),
            worker: thread::spawn(move || {
                receive.recv().unwrap();
                Ok((Vec::new(), Vec::new()))
            }),
        },
        now,
    );
    collection.request();
    let first = collection.indicator(now).unwrap();
    assert_ne!(collection.indicator(now + FRAME_INTERVAL).unwrap(), first);
    send.send(()).unwrap();
    collection.finish(now).unwrap().unwrap();
    assert_eq!(collection.indicator(now + FRAME_INTERVAL), None);
    assert!(!collection.due(now, interval));
    assert!(collection.due(now + interval, interval));
}
