pub use crate::render::OutputFormat;
use chrono::{DateTime, Local};
use std::io::{self, Write};

const ENTER_ALT_SCREEN: &[u8] = b"\x1b[?1049h";
const EXIT_ALT_SCREEN: &[u8] = b"\x1b[?1049l";
const CLEAR_SCREEN: &[u8] = b"\x1b[H\x1b[2J\x1b[3J";

/// Configuration for continuous watch mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WatchConfig {
    pub format: OutputFormat,
    pub show_pct: bool,
    pub interval_secs: u64,
    pub is_tty: bool,
    pub now_anchored: bool,
    pub launched: DateTime<Local>,
}

/// Run the watch refresh loop until `wait_next` returns `false` or stdout closes.
pub fn run_watch<N, F, S, W, E>(
    config: &WatchConfig,
    mut now_fn: N,
    mut collect_and_render: F,
    mut wait_next: S,
    out: &mut W,
    err: &mut E,
) -> io::Result<()>
where
    N: FnMut() -> DateTime<Local>,
    F: FnMut(DateTime<Local>, bool) -> Result<String, String>,
    S: FnMut(u64) -> bool,
    W: Write,
    E: Write,
{
    let alt_screen = config.format == OutputFormat::Pretty && config.is_tty;
    if alt_screen && let Err(e) = out.write_all(ENTER_ALT_SCREEN) {
        return if e.kind() == io::ErrorKind::BrokenPipe {
            Ok(())
        } else {
            Err(e)
        };
    }

    let loop_res = run_watch_loop(
        config,
        alt_screen,
        &mut now_fn,
        &mut collect_and_render,
        &mut wait_next,
        out,
        err,
    );

    if alt_screen
        && let Err(e) = out.write_all(EXIT_ALT_SCREEN).and_then(|()| out.flush())
        && e.kind() != io::ErrorKind::BrokenPipe
        && loop_res.is_ok()
    {
        return Err(e);
    }

    match loop_res {
        Ok(()) => {
            if config.format == OutputFormat::Pretty
                && let Err(e) = out.write_all(b"Stopped.\n").and_then(|()| out.flush())
                && e.kind() != io::ErrorKind::BrokenPipe
            {
                return Err(e);
            }
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(e) => Err(e),
    }
}

fn run_watch_loop<N, F, S, W, E>(
    config: &WatchConfig,
    alt_screen: bool,
    now_fn: &mut N,
    collect_and_render: &mut F,
    wait_next: &mut S,
    out: &mut W,
    err: &mut E,
) -> io::Result<()>
where
    N: FnMut() -> DateTime<Local>,
    F: FnMut(DateTime<Local>, bool) -> Result<String, String>,
    S: FnMut(u64) -> bool,
    W: Write,
    E: Write,
{
    let mut first = true;
    loop {
        let now = now_fn();
        if config.format == OutputFormat::Pretty {
            if alt_screen {
                out.write_all(CLEAR_SCREEN)?;
            }
            let note = if config.now_anchored {
                format!(" (since {})", config.launched.format("%H:%M:%S"))
            } else {
                String::new()
            };
            writeln!(
                out,
                "last refreshed: {}{} | every {}s — Ctrl+C to stop",
                now.format("%H:%M:%S %Z"),
                note,
                config.interval_secs
            )?;
        }
        match collect_and_render(now, first) {
            Ok(output) => {
                out.write_all(output.as_bytes())?;
                first = false;
            }
            Err(msg) => {
                let _ = writeln!(err, "agburn: {msg}");
            }
        }
        out.flush()?;
        if !wait_next(config.interval_secs) {
            break;
        }
    }
    Ok(())
}
