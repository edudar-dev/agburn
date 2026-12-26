use agburn::pricing::{command::PricingCommand, process::run_cancellable};
use std::fs::{self, File};
use std::os::windows::fs::OpenOptionsExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(20);

#[test]
fn cancellation_stops_windows_launcher_and_worker() {
    let dir = std::env::temp_dir().join(format!("agburn-job-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let launcher = dir.join("launcher.cmd");
    let worker = dir.join("worker.cmd");
    let ready = dir.join("ready");
    let log = dir.join("log");
    fs::write(
        &launcher,
        r#"@echo off
cmd.exe /d /c call "%~dp0worker.cmd" > "%~dp0log"
"#,
    )
    .unwrap();
    fs::write(
        &worker,
        r#"@echo off
echo ready > "%~dp0ready"
:running
if exist "%~dp0launcher.cmd" goto running
"#,
    )
    .unwrap();
    let command = PricingCommand {
        program: "cmd.exe".into(),
        args: vec![
            "/d".into(),
            "/c".into(),
            "call".into(),
            launcher.clone().into_os_string(),
        ],
    };
    let cancelled = AtomicBool::new(false);
    let deadline = Instant::now() + TIMEOUT;
    let (started, result) = std::thread::scope(|scope| {
        let run = scope.spawn(|| run_cancellable(&command, TIMEOUT, &cancelled));
        while !ready.exists() && !run.is_finished() && Instant::now() < deadline {
            std::thread::yield_now();
        }
        let started = ready.exists();
        cancelled.store(true, Ordering::Release);
        (started, run.join())
    });
    // The worker holds its redirected stdout open until it exits. On
    // failure, removing the launcher also releases the worker's loop.
    let mut stopped = false;
    while Instant::now() < deadline && started {
        if File::options().read(true).share_mode(0).open(&log).is_ok() {
            stopped = true;
            break;
        }
        std::thread::yield_now();
    }
    fs::remove_file(launcher).unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(
        started && stopped,
        "worker did not start or stop: {result:?}"
    );
    assert!(String::from(result.unwrap().unwrap_err()).contains("cancelled"));
}
