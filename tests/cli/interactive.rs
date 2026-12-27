use super::{TempDir, agburn_command, write_exec};
use rustix::{event, pty, termios};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::process::Child;

const WAIT: event::Timespec = event::Timespec {
    tv_sec: 10,
    tv_nsec: 0,
};
fn deadline() -> std::time::Instant {
    std::time::Instant::now() + std::time::Duration::from_secs(WAIT.tv_sec as u64)
}

struct Watch {
    child: Child,
    master: File,
    slave: File,
    home: TempDir,
}

fn terminal_pair() -> (File, File) {
    let master =
        File::from(pty::openpt(pty::OpenptFlags::RDWR | pty::OpenptFlags::NOCTTY).unwrap());
    pty::grantpt(&master).unwrap();
    pty::unlockpt(&master).unwrap();
    let name = pty::ptsname(&master, Vec::new()).unwrap();
    let slave = File::options()
        .read(true)
        .write(true)
        .open(std::ffi::OsStr::from_bytes(name.as_bytes()))
        .unwrap();
    termios::tcsetwinsize(
        &slave,
        termios::Winsize {
            ws_row: 24,
            ws_col: 200,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    (master, slave)
}

impl Watch {
    fn start(script: &str, args: &[&str]) -> Self {
        let home = TempDir::new("interactive");
        let pricing = home.0.join("pricing");
        write_exec(&pricing, script);
        let (master, slave) = terminal_pair();
        let mut command = agburn_command(&home.0, &pricing);
        // crossterm prefers /dev/tty. Detach from the test runner's controlling
        // terminal so it measures the slave wired to stdout instead.
        // SAFETY: setsid is async-signal-safe and the closure touches no shared state.
        unsafe {
            command.pre_exec(|| {
                rustix::process::setsid()?;
                Ok(())
            });
        }
        let child = command
            .args(["--watch", "-a", "codex"])
            .args(args)
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .spawn()
            .unwrap();
        Self {
            child,
            master,
            slave,
            home,
        }
    }

    fn until(&mut self, expected: &str) -> String {
        self.until_count(expected, 1)
    }

    fn until_count(&mut self, expected: &str, count: usize) -> String {
        let mut output = String::new();
        while output.matches(expected).count() < count {
            let mut fds = [event::PollFd::new(&self.master, event::PollFlags::IN)];
            assert_ne!(
                event::poll(&mut fds, Some(&WAIT)).unwrap(),
                0,
                "waiting for {expected}: {output}"
            );
            let mut bytes = [0; 4096];
            let count = self.master.read(&mut bytes).unwrap();
            assert!(count > 0);
            output.push_str(&String::from_utf8_lossy(&bytes[..count]));
        }
        output
    }

    fn key(&mut self, key: &[u8]) {
        self.master.write_all(key).unwrap();
    }

    fn quit(mut self, key: &[u8]) {
        self.key(key);
        let frame = self.until("Stopped.");
        assert!(frame.contains("\x1b[?1049l"));
        assert!(self.child.wait().unwrap().success());
        assert!(
            termios::tcgetattr(&self.slave)
                .unwrap()
                .local_modes
                .contains(termios::LocalModes::ICANON)
        );
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            self.child.kill().unwrap();
            self.child.wait().unwrap();
        }
    }
}

const REPORT: &str = r#"[ "$1" = session ] || exit 9
printf '[{"agent":"codex","period":"kept","totalCost":2,"modelBreakdowns":[{"modelName":"model-a","cost":2}]}]'"#;

#[test]
fn watch_model_pipes_align_across_toggles() {
    let report = r#"printf '[{"agent":"codex","period":"one","totalCost":2,"modelBreakdowns":[{"modelName":"solo","cost":2}]},{"agent":"codex","period":"two","totalCost":5,"modelBreakdowns":[{"modelName":"long-model","cost":4},{"modelName":"short","cost":1}]}]'"#;
    for args in [&["--by-model"][..], &["--by-model", "-p"]] {
        let mut watch = Watch::start(report, args);
        let initial = watch.until_count("(untitled)", 2);
        watch.key(b"m");
        let collapsed = watch.until_count("(untitled)", 2);
        watch.key(b"m");
        let expanded = watch.until_count("(untitled)", 2);
        let header = |frame: &str| {
            frame
                .lines()
                .rfind(|line| line.starts_with("AGENT"))
                .unwrap()
                .to_owned()
        };
        let plain = header(&collapsed);
        assert!(!plain.contains("MODEL"));
        assert!(plain.contains(" | "));
        assert!(!collapsed.contains("solo"));
        for frame in [&initial, &expanded] {
            let header = header(frame);
            assert_eq!(header.contains("SHARE"), args.contains(&"-p"));
            assert!(header.contains(" | MODEL"));
            let model = header.find("MODEL").unwrap();
            let total_end = header.find("TOTAL").unwrap() + "TOTAL".len();
            let pipes = |line: &str| {
                line.match_indices(" | ")
                    .map(|(index, _)| index)
                    .collect::<Vec<_>>()
            };
            assert_eq!(pipes(&header).len(), pipes(&plain).len() + 1);
            for (name, cost) in [
                ("solo", "$2.00"),
                ("2 models", "$5.00"),
                ("  long-model", "$4.00"),
                ("  short", "$1.00"),
            ] {
                let row = frame.lines().find(|line| line.contains(name)).unwrap();
                assert_eq!(pipes(row), pipes(&header));
                assert!(row[model..].starts_with(name));
                assert!(row[..total_end].ends_with(cost));
            }
        }
        let width = 90;
        termios::tcsetwinsize(
            &watch.slave,
            termios::Winsize {
                ws_row: 24,
                ws_col: width,
                ws_xpixel: 0,
                ws_ypixel: 0,
            },
        )
        .unwrap();
        watch.key(b"m");
        watch.until("MODEL off");
        watch.key(b"m");
        let narrow = watch.until("$4.00");
        assert_eq!(header(&narrow), header(&expanded)[..usize::from(width)]);
        watch.quit(b"q");
    }
}

#[test]
fn toggle_uses_cached_unified_codex_rows() {
    let mut watch = Watch::start(&format!("echo run >> \"$HOME/runs\"\n{REPORT}"), &[]);
    watch.until("$2.00");
    watch.key(b"m");
    watch.until("model-a");
    assert_eq!(
        fs::read_to_string(watch.home.0.join("runs")).unwrap(),
        "run\n"
    );
    watch.quit(b"q");
}

#[test]
fn failed_refresh_keeps_table_and_ctrl_c_restores_terminal() {
    let mut watch = Watch::start(
        &format!(
            r#"if [ -f "$HOME/once" ]; then echo failed >&2; exit 1; fi
touch "$HOME/once"
{REPORT}"#
        ),
        &["--by-model"],
    );
    watch.until("model-a");
    watch.key(b"r");
    assert!(watch.until("failed").contains("Error:"));
    watch.key(b"m");
    watch.until("$2.00");
    watch.quit(b"\x03");
}

#[test]
fn first_failure_and_retry_only_show_empty_after_success() {
    let script = r#"if [ -f "$HOME/once" ]; then
printf '[]'
else
touch "$HOME/once"
echo failed >&2
exit 1
fi"#;
    let mut watch = Watch::start(script, &[]);
    let failed = watch.until(": failed");
    assert!(failed.contains("Error:"));
    assert!(failed.contains("Loading"));
    assert!(!failed.contains("no sessions"));
    watch.key(b"r");
    let retry = watch.until("no sessions in window yet");
    assert!(retry.contains("Refreshing"));
    assert!(!retry.contains("Error:"));
    watch.quit(b"q");
}

#[test]
fn refresh_during_collection_is_ignored_and_quit_reaps_child() {
    let script = r#"echo $$ >> "$HOME/pid"
while [ -e "$HOME/pid" ]; do :; done"#;
    let mut watch = Watch::start(script, &[]);
    let pending = watch.until("Loading");
    assert!(pending.contains("Refreshing"));
    assert!(!pending.contains("no sessions"));
    let indicator = crossterm::cursor::MoveTo("Refreshing ".len() as u16, 0);
    watch.until(&indicator.to_string());
    let path = watch.home.0.join("pid");
    let deadline = deadline();
    let pid = loop {
        if let Ok(pid) = fs::read_to_string(&path)
            && pid.ends_with('\n')
        {
            break pid;
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    };
    watch.key(b"rm");
    watch.until("MODEL");
    assert_eq!(fs::read_to_string(path).unwrap(), pid);
    watch.quit(b"q");
    assert!(
        !std::process::Command::new("kill")
            .args(["-0", pid.trim()])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success()
    );
}

const SESSIONS: &str = r#"printf '[{"agent":"codex","period":"e","totalCost":1},{"agent":"codex","period":"d","totalCost":2},{"agent":"codex","period":"c","totalCost":3},{"agent":"codex","period":"b","totalCost":4},{"agent":"codex","period":"a","totalCost":5}]'"#;

#[test]
fn sorting_only_reorders_selected_rows() {
    let limit = 2;
    let mut watch = Watch::start(SESSIONS, &["-n", &limit.to_string()]);
    let original = watch.until_count("(untitled)", limit);
    assert!(original.find("$1.00").unwrap() < original.find("$2.00").unwrap());
    watch.key(b"s");
    let by_cost = watch.until_count("(untitled)", limit);
    assert!(by_cost.find("$2.00").unwrap() < by_cost.find("$1.00").unwrap());
    assert!(!by_cost.contains("$3.00"));
    watch.key(b"s");
    let by_update = watch.until_count("(untitled)", limit);
    assert!(by_update.find("$1.00").unwrap() < by_update.find("$2.00").unwrap());
    watch.quit(b"q");
}

#[test]
fn scroll_keeps_header_and_clamps_at_both_ends() {
    let mut watch = Watch::start(SESSIONS, &[]);
    watch.until("$5.00");
    termios::tcsetwinsize(
        &watch.slave,
        termios::Winsize {
            ws_row: 5,
            ws_col: 90,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    watch.key(b"\x1b[B");
    let frame = watch.until("$3.00");
    assert!(frame.contains("UPDATED") && !frame.contains("$1.00"));
    watch.key(b"\x1b[6~");
    let frame = watch.until("$5.00");
    assert!(!frame.contains("$2.00"));
    watch.key(b"\x1b[B");
    assert!(watch.until("$5.00").contains("$4.00"));
    watch.key(b"\x1b[A");
    assert!(watch.until("$4.00").contains("$3.00"));
    watch.key(b"\x1b[5~");
    assert!(watch.until("$2.00").contains("$1.00"));
    watch.quit(b"q");
}

#[test]
fn failed_retry_keeps_last_row_visible_in_a_short_terminal() {
    let script = format!(
        r#"if [ -f "$HOME/first" ]; then
echo failed >&2
exit 1
fi
touch "$HOME/first"
{SESSIONS}"#
    );
    let mut watch = Watch::start(&script, &[]);
    watch.until("$5.00");
    termios::tcsetwinsize(
        &watch.slave,
        termios::Winsize {
            ws_row: 5,
            ws_col: 90,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    watch.key(b"r");
    watch.until(": failed");
    for cost in ["$2.00", "$3.00", "$4.00", "$5.00"] {
        watch.key(b"\x1b[B");
        watch.until(cost);
    }
    watch.key(b"r");
    let retry = watch.until_count("$0.00", 2);
    assert!(retry.contains("Refreshing"));
    assert!(retry.contains(": failed"));
    assert!(!retry.contains("$4.00"));
    watch.quit(b"q");
}

#[test]
fn refresh_preserves_position_and_clamps_shorter_reports() {
    let script = format!(
        r#"if [ -f "$HOME/second" ]; then
{REPORT}
elif [ -f "$HOME/first" ]; then
touch "$HOME/second"
{updated}
else
touch "$HOME/first"
{SESSIONS}
fi"#,
        updated = SESSIONS.replace("\"totalCost\":5", "\"totalCost\":6")
    );
    let mut watch = Watch::start(&script, &[]);
    watch.until("$5.00");
    termios::tcsetwinsize(
        &watch.slave,
        termios::Winsize {
            ws_row: 5,
            ws_col: 90,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    watch.key(b"\x1b[6~");
    watch.until("$4.00");
    watch.key(b"r");
    let frame = watch.until("$6.00");
    assert!(frame.contains("Refreshing"));
    assert!(frame.contains("$4.00"));
    assert!(!frame.contains("$1.00"));
    watch.key(b"r");
    watch.until("kept");
    watch.quit(b"q");
}

#[test]
fn piped_watch_interrupt_reaches_pricing_in_foreground_group() {
    let dir = TempDir::new("interrupt");
    let pricing = dir.0.join("pricing");
    write_exec(
        &pricing,
        r#"trap 'echo interrupted > "$HOME/received"; exit 1' INT
kill -INT 0
while [ -e "$HOME/pricing" ]; do :; done"#,
    );
    let mut child = agburn_command(&dir.0, &pricing)
        .args(["--watch", "-f", "csv"])
        .process_group(0)
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let deadline = deadline();
    while child.try_wait().unwrap().is_none() {
        if std::time::Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("watch did not stop");
        }
        std::thread::yield_now();
    }
    assert!(dir.0.join("received").exists());
}
