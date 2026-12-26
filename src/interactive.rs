use super::{CliOptions, INTERRUPTED, collect_rows};
use agburn::{
    aggregate::Row,
    render::{render_pretty, render_pretty_by_model},
};
use chrono::{DateTime, Local};
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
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

const INPUT_POLL: Duration = Duration::from_millis(50);

type Report = Result<(Vec<Row>, Vec<String>), String>;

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
        let worker = thread::Builder::new().spawn(move || collect_rows(&opts, now, &request))?;
        Ok(Self { cancelled, worker })
    }

    fn finish(self) -> io::Result<Report> {
        self.worker
            .join()
            .map_err(|_| io::Error::other("refresh worker panicked"))
    }
}

struct View {
    rows: Vec<Row>,
    by_model: bool,
    message: String,
    refreshed: DateTime<Local>,
}

enum Action {
    Quit,
    Refresh,
    Redraw,
    Ignore,
}

impl View {
    fn key(&mut self, key: KeyEvent) -> Action {
        if key.kind == KeyEventKind::Release {
            return Action::Ignore;
        }
        match key.code {
            KeyCode::Char('q') => Action::Quit,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => Action::Quit,
            KeyCode::Char('r') => Action::Refresh,
            KeyCode::Char('m') => {
                self.by_model = !self.by_model;
                Action::Redraw
            }
            _ => Action::Ignore,
        }
    }

    fn update(&mut self, report: Report, now: DateTime<Local>) {
        match report {
            Ok((rows, warnings)) => {
                self.rows = rows;
                self.refreshed = now;
                self.message = warnings.join(" | ");
            }
            Err(error) => self.message = format!("Error: {error}"),
        }
    }

    fn draw(&self, opts: &CliOptions, refreshing: bool) -> io::Result<()> {
        let status = if refreshing {
            "Refreshing".to_owned()
        } else {
            self.refreshed.format("%H:%M:%S %Z").to_string()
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
        let table = render(&self.rows, opts.show_pct, Some(*self.refreshed.offset()));
        let message = self.message.replace(char::is_control, " ");
        let mut out = io::stdout().lock();
        execute!(out, MoveTo(0, 0), Clear(ClearType::All))?;
        write!(
            out,
            "{status} | m {models} | r refresh | q/Ctrl+C quit | {message}\r\n"
        )?;
        out.write_all(table.replace('\n', "\r\n").as_bytes())?;
        out.flush()
    }
}

pub(super) fn run(opts: CliOptions, launched: DateTime<Local>) -> io::Result<()> {
    with_terminal(|| watch(opts, launched))
}

fn with_terminal(run: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    terminal::enable_raw_mode()?;
    let result = execute!(io::stdout(), EnterAlternateScreen, Hide).and_then(|()| run());
    let screen = execute!(io::stdout(), Show, LeaveAlternateScreen);
    let mode = terminal::disable_raw_mode();
    result.and(screen).and(mode)
}

fn watch(opts: CliOptions, launched: DateTime<Local>) -> io::Result<()> {
    let mut view = View {
        rows: Vec::new(),
        by_model: opts.by_model,
        message: String::new(),
        refreshed: launched,
    };
    let mut refresh = None;
    let result = event_loop(opts, &mut view, &mut refresh, Instant::now);
    if let Some(active) = refresh {
        active.cancelled.store(true, Ordering::Release);
        let _report = active.finish()?;
    }
    result
}

fn event_loop(
    opts: CliOptions,
    view: &mut View,
    refresh: &mut Option<Refresh>,
    clock: impl Fn() -> Instant,
) -> io::Result<()> {
    let interval = Duration::from_secs(opts.interval_secs);
    let mut last = None;
    let mut redraw = false;
    while !INTERRUPTED.load(Ordering::Acquire) {
        if refresh
            .as_ref()
            .is_some_and(|active| active.worker.is_finished())
            && let Some(active) = refresh.take()
        {
            view.update(active.finish()?, Local::now());
            last = Some(clock());
            redraw = true;
        }
        if refresh.is_none() && last.is_none_or(|time| clock().duration_since(time) >= interval) {
            *refresh = Some(Refresh::start(opts, Local::now())?);
            redraw = true;
        }
        if redraw {
            view.draw(&opts, refresh.is_some())?;
            redraw = false;
        }
        if event::poll(INPUT_POLL)?
            && let Event::Key(key) = event::read()?
        {
            match view.key(key) {
                Action::Quit => break,
                Action::Refresh if refresh.is_none() => last = None,
                Action::Redraw => redraw = true,
                _ => {}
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
    assert!(
        result
            .stdout
            .windows(b"\x1b[?1049l".len())
            .any(|bytes| bytes == b"\x1b[?1049l")
    );
    assert_eq!(
        termios::tcgetattr(&slave).unwrap().local_modes & raw_flags,
        before
    );
}
