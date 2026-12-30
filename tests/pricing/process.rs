#![cfg(unix)]

use agburn::pricing::{
    command::PricingCommand,
    process::{run_cancellable, run_sessions},
};
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

const TEST_TIMEOUT: Duration = Duration::from_secs(10);
const LARGE_PIPE_ITERATIONS: usize = 10000;
const EXPECTED_STDOUT_BYTES: usize = 160000;
const STDERR_ITERATIONS: usize = 1000;
const MAX_ERROR_BYTES: usize = 5000;
static NEXT_DIRECTORY: AtomicUsize = AtomicUsize::new(0);

struct Helper(PathBuf);

impl Helper {
    fn new(body: &str) -> Self {
        let directory = std::env::temp_dir().join(format!(
            "agburn-process-{}-{}",
            std::process::id(),
            NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        let helper = Self(directory);
        write_from_child_process(&helper.path(), &format!("#!/bin/sh\n{body}\n"));
        fs::set_permissions(helper.path(), fs::Permissions::from_mode(0o700)).unwrap();
        helper
    }

    fn path(&self) -> PathBuf {
        self.0.join("pricing helper 東京")
    }

    fn command(&self) -> PricingCommand {
        PricingCommand {
            program: self.path().into_os_string(),
            args: ["$HOME ; literal", "", "session", "--json"]
                .into_iter()
                .map(Into::into)
                .collect(),
        }
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

/// Linux refuses to execute a file that any process holds open for writing. A test
/// thread that spawns while this process has the script open passes the descriptor to
/// its child until that child calls exec, so only a separate process may open it.
fn write_from_child_process(path: &Path, content: &str) {
    let mut writer = Command::new("/bin/sh")
        .args(["-c", r#"cat > "$1""#, "sh"])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    writer
        .stdin
        .take()
        .unwrap()
        .write_all(content.as_bytes())
        .unwrap();
    assert!(writer.wait().unwrap().success());
}

#[test]
fn executes_literal_arguments_with_telemetry_disabled_and_null_stdin() {
    let helper = Helper::new(
        r#"[ "$DO_NOT_TRACK" = 1 ] && [ "$#" = 4 ] &&
[ "$1" = '$HOME ; literal' ] && [ "$2" = '' ] &&
[ "$3" = session ] && [ "$4" = --json ] || exit 3
if read -r line; then exit 4; fi
printf '[{"id":"synthetic","inputTokens":7}]'"#,
    );
    let sessions = run_sessions(&helper.command(), TEST_TIMEOUT).unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0]["id"], "synthetic");
    assert_eq!(sessions[0]["inputTokens"], 7);
}

#[test]
fn drains_both_pipes_even_when_they_exceed_pipe_capacity() {
    let helper = Helper::new(
        r#"printf '[{"id":"'
i=0
while [ "$i" -lt ITERATIONS ]; do
  printf 'synthetic-title-'
  printf 'synthetic-diagnostic-' >&2
  i=$((i + 1))
done
printf '"}]'"#
            .replace("ITERATIONS", &LARGE_PIPE_ITERATIONS.to_string())
            .as_str(),
    );
    let sessions = run_sessions(&helper.command(), TEST_TIMEOUT).unwrap();
    assert_eq!(
        sessions[0]["id"].as_str().unwrap().len(),
        EXPECTED_STDOUT_BYTES
    );
}

#[test]
fn nonzero_exit_reports_program_status_and_bounded_lossy_stderr_tail() {
    let helper = Helper::new(
        r#"printf 'discard-this-prefix' >&2
i=0
while [ "$i" -lt ITERATIONS ]; do printf 'diagnostic' >&2; i=$((i + 1)); done
printf '\377tail-marker' >&2
exit 17"#
            .replace("ITERATIONS", &STDERR_ITERATIONS.to_string())
            .as_str(),
    );
    let error = run_sessions(&helper.command(), TEST_TIMEOUT).unwrap_err();
    assert!(error.contains("pricing helper 東京"), "{error}");
    assert!(error.contains("17"), "{error}");
    assert!(error.contains("�tail-marker"), "{error}");
    assert!(!error.contains("discard-this-prefix"));
    assert!(error.len() < MAX_ERROR_BYTES);
}

#[test]
fn successful_exit_requires_valid_utf8_and_valid_sessions() {
    for (body, diagnostic) in [
        ("printf '\\377'", "not valid UTF-8"),
        ("printf 'ERROR unavailable'", "invalid pricing JSON"),
        ("printf '{\"session\":42}'", "invalid pricing envelope"),
        ("printf '[{\"inputTokens\":null}]'", "inputTokens"),
        ("exit 0", "invalid pricing JSON"),
    ] {
        let helper = Helper::new(body);
        let error = run_sessions(&helper.command(), TEST_TIMEOUT).unwrap_err();
        assert!(error.contains(diagnostic), "{error}");
    }
}

#[test]
fn missing_executable_reports_a_path_and_actionable_diagnostic() {
    let helper = Helper::new("exit 0");
    fs::remove_file(helper.path()).unwrap();
    let error = run_sessions(&helper.command(), TEST_TIMEOUT).unwrap_err();
    assert!(error.contains("cannot start"), "{error}");
    assert!(error.contains("pricing helper 東京"), "{error}");
    assert!(error.contains("executable path and permissions"), "{error}");
}

#[test]
fn permission_denial_is_an_actionable_error() {
    let helper = Helper::new("exit 0");
    fs::set_permissions(helper.path(), fs::Permissions::from_mode(0o600)).unwrap();
    let error = run_sessions(&helper.command(), TEST_TIMEOUT).unwrap_err();
    assert!(error.contains("cannot start"), "{error}");
    assert!(error.contains("permissions"), "{error}");
}

#[test]
fn zero_timeout_terminates_a_child_that_would_run_indefinitely() {
    let helper = Helper::new("while :; do :; done");
    let error = run_sessions(&helper.command(), Duration::ZERO).unwrap_err();
    assert!(error.contains("timed out"), "{error}");
    assert!(!error.contains("cannot reap"), "{error}");
    let pid = error
        .split("child PID ")
        .nth(1)
        .unwrap()
        .split(')')
        .next()
        .unwrap();
    let is_present = Command::new("/bin/kill")
        .args(["-0", pid])
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success();
    if is_present {
        // A cleanup regression must fail without leaving the busy helper running.
        Command::new("/bin/kill")
            .args(["-9", pid])
            .status()
            .unwrap();
    }
    assert!(!is_present, "timed-out child {pid} still exists");
}

#[test]
fn cancellation_reaps_running_pricing_child() {
    cancel_after_start(
        r#"echo $$ > "$1"
while [ -e "$1" ]; do :; done"#,
    );
}

#[test]
fn cancellation_stops_pricing_behind_a_launcher() {
    cancel_after_start(
        r#"(
while [ -e "$1" ]; do :; done
) &
echo $! > "$1"
wait"#,
    );
}

#[test]
fn cancellation_stops_pipe_writers_after_launcher_exit() {
    cancel_after_start(
        r#"(
while [ -e "$1" ]; do :; done
) &
echo $! > "$1"
exit 0"#,
    );
}

fn cancel_after_start(script: &str) {
    let helper = Helper::new(script);
    let pid_file = helper.0.join("pid");
    fs::write(&pid_file, "").unwrap();
    let mut command = helper.command();
    command.args[0] = pid_file.clone().into_os_string();
    let cancelled = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let worker = scope.spawn(|| run_cancellable(&command, TEST_TIMEOUT, &cancelled));
        let deadline = std::time::Instant::now() + TEST_TIMEOUT;
        let pid = loop {
            if let Ok(pid) = fs::read_to_string(&pid_file)
                && let Ok(pid) = pid.trim().parse::<u32>()
            {
                break pid;
            }
            // Without this, a helper that never starts surfaces only as the deadline.
            if worker.is_finished() {
                let outcome = worker.join().unwrap();
                panic!("pricing worker finished before writing its PID: {outcome:?}");
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        };
        cancelled.store(true, Ordering::Release);
        let error = String::from(worker.join().unwrap().unwrap_err());
        assert!(error.contains("cancelled"), "{error}");
        while Command::new("/bin/kill")
            .args(["-0", &pid.to_string()])
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success()
        {
            assert!(std::time::Instant::now() < deadline, "worker still alive");
            std::thread::yield_now();
        }
    });
}
