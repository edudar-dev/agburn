use super::{command::PricingCommand, parse_sessions};
use serde_json::{Map, Value};
use std::io::{self, Read};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(10);
const STDERR_TAIL_BYTES: usize = 4096;
const READ_BUFFER_BYTES: usize = 8192;

/// Execute directly with null stdin and DO_NOT_TRACK=1, validating UTF-8 sessions.
///
/// The timeout covers execution and concurrent pipe capture. Errors identify the
/// program; nonzero exits include a bounded, lossily decoded stderr tail. Timeout
/// kills and reaps only the direct child, or reports cleanup failure if the OS
/// denies termination. Reader threads are detached so descendant
/// pipe handles cannot block return; they live until those handles close. Overrides
/// should therefore avoid spawning descendants that retain stdout/stderr handles.
pub fn run_sessions(
    command: &PricingCommand,
    timeout: Duration,
) -> Result<Vec<Map<String, Value>>, String> {
    run_pricing(command, timeout, None).map_err(String::from)
}

/// A report failure can leave the last good view visible. Failed cleanup
/// must also reach the caller when cancellation races with terminal shutdown.
#[derive(Debug)]
pub enum PricingError {
    Report(String),
    Cleanup(String),
}

impl From<String> for PricingError {
    fn from(message: String) -> Self {
        Self::Report(message)
    }
}

impl From<PricingError> for String {
    fn from(error: PricingError) -> Self {
        match error {
            PricingError::Report(message) | PricingError::Cleanup(message) => message,
        }
    }
}

/// Cancel the isolated pricing tree, including launchers holding output pipes open.
pub fn run_cancellable(
    command: &PricingCommand,
    timeout: Duration,
    cancelled: &AtomicBool,
) -> Result<Vec<Map<String, Value>>, PricingError> {
    run_pricing(command, timeout, Some(cancelled))
}

fn run_pricing(
    command: &PricingCommand,
    timeout: Duration,
    cancelled: Option<&AtomicBool>,
) -> Result<Vec<Map<String, Value>>, PricingError> {
    let deadline = Instant::now().checked_add(timeout).ok_or_else(|| {
        format!(
            "pricing command {:?}: timeout is too large",
            command.program
        )
    })?;
    check_cancelled(cancelled)?;
    let mut process = Command::new(&command.program);
    let tree = cancelled
        .map(|_| PricingTree::prepare(&mut process))
        .transpose()?;
    let mut child = process
        .args(&command.args)
        .env("DO_NOT_TRACK", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            format!(
                "cannot start pricing command {:?}: {error}; check the executable path and permissions",
                command.program
            )
        })?;
    let mut reaped = false;
    let child_pid = child.id();
    let result = (|| {
        if let Some(tree) = &tree {
            tree.attach(&child)?;
        }
        let stdout = child.stdout.take().ok_or("stdout pipe unavailable")?;
        let stderr = child.stderr.take().ok_or("stderr pipe unavailable")?;
        let stdout = start_capture(stdout, read_stdout)?;
        let stderr = start_capture(stderr, read_stderr_tail)?;
        // Keep the leader's PID reserved until both pipes close. A writer
        // may have moved to another group, leaving the old ID reusable.
        let stdout = captured(stdout, deadline, cancelled, "stdout")?;
        let stderr = captured(stderr, deadline, cancelled, "stderr")?;
        let status = loop {
            check_cancelled(cancelled)?;
            let remaining = remaining(deadline)?;
            if let Some(status) = child
                .try_wait()
                .map_err(|error| format!("cannot wait for child: {error}"))?
            {
                reaped = true;
                break status;
            }
            thread::sleep(POLL_INTERVAL.min(remaining));
        };
        if !status.success() {
            return Err(format!(
                "exited with {status}: {}",
                String::from_utf8_lossy(&stderr).trim()
            ));
        }
        let output = String::from_utf8(stdout)
            .map_err(|error| format!("stdout is not valid UTF-8: {error}"))?;
        parse_sessions(&output)
    })();
    let describe = |error| {
        format!(
            "pricing command {:?} (child PID {child_pid}): {error}",
            command.program
        )
    };
    match result {
        Err(error) => {
            let stop = if reaped {
                Ok(())
            } else {
                tree.as_ref().map_or(Ok(()), |tree| tree.stop(&child))
            };
            let reap = if reaped {
                Ok(())
            } else {
                terminate(&mut child)
            };
            match stop.and(reap) {
                Ok(()) => Err(PricingError::Report(describe(error))),
                Err(cleanup) => Err(PricingError::Cleanup(describe(format!(
                    "{error}; {cleanup}"
                )))),
            }
        }
        Ok(rows) => Ok(rows),
    }
}

fn check_cancelled(cancelled: Option<&AtomicBool>) -> Result<(), String> {
    if cancelled.is_some_and(|flag| flag.load(Ordering::Acquire)) {
        return Err("pricing cancelled".into());
    }
    Ok(())
}

fn remaining(deadline: Instant) -> Result<Duration, String> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|remaining| !remaining.is_zero())
        .ok_or_else(|| "timed out waiting for execution or output capture".to_owned())
}

fn start_capture(
    mut pipe: impl Read + Send + 'static,
    read: fn(&mut dyn Read) -> io::Result<Vec<u8>>,
) -> Result<Receiver<io::Result<Vec<u8>>>, String> {
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .spawn(move || {
            // After timeout, the receiver is gone; the pipe still closes on return.
            let _ = sender.send(read(&mut pipe));
        })
        .map_err(|error| format!("cannot start output capture: {error}"))?;
    Ok(receiver)
}

fn read_stdout(pipe: &mut dyn Read) -> io::Result<Vec<u8>> {
    let mut output = Vec::new();
    pipe.read_to_end(&mut output)?;
    Ok(output)
}

fn read_stderr_tail(pipe: &mut dyn Read) -> io::Result<Vec<u8>> {
    let mut tail = Vec::new();
    let mut buffer = [0; READ_BUFFER_BYTES];
    loop {
        let count = match pipe.read(&mut buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if count == 0 {
            return Ok(tail);
        }
        tail.extend_from_slice(&buffer[..count]);
        tail.drain(..tail.len().saturating_sub(STDERR_TAIL_BYTES));
    }
}

fn captured(
    receiver: Receiver<io::Result<Vec<u8>>>,
    deadline: Instant,
    cancelled: Option<&AtomicBool>,
    stream: &str,
) -> Result<Vec<u8>, String> {
    loop {
        check_cancelled(cancelled)?;
        let wait = remaining(deadline)?.min(POLL_INTERVAL);
        match receiver.recv_timeout(wait) {
            Ok(result) => return result.map_err(|error| format!("cannot read {stream}: {error}")),
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(format!("lost {stream} capture"));
            }
        }
    }
}

fn terminate(child: &mut Child) -> Result<(), String> {
    match child.kill() {
        Ok(()) => child
            .wait()
            .map(|_| ())
            .map_err(|error| format!("cannot reap child: {error}")),
        Err(kill_error) => match child.try_wait() {
            Ok(Some(_)) => Ok(()),
            Ok(None) => Err(format!(
                "cannot kill child: {kill_error}; child may remain running and unreaped"
            )),
            Err(wait_error) => Err(format!(
                "cannot kill child: {kill_error}; cannot check child status: {wait_error}; child may remain unreaped"
            )),
        },
    }
}

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix::PricingTree;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::PricingTree;
