use super::{TempDir, agburn_command, write_exec};
use rustix::{event, pty, termios};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::process::Child;

const WAIT: event::Timespec = event::Timespec {
    tv_sec: 10,
    tv_nsec: 0,
};
const EXIT_SCREEN: &str = "\x1b[?1049l";

struct Watch {
    child: Child,
    master: File,
    slave: File,
    home: TempDir,
}

fn read_until(master: &mut File, expected: &str) -> String {
    let mut output = String::new();
    while !output.contains(expected) {
        let mut fds = [event::PollFd::new(&*master, event::PollFlags::IN)];
        assert_ne!(
            event::poll(&mut fds, Some(&WAIT)).unwrap(),
            0,
            "waiting for {expected}: {output}"
        );
        let mut bytes = [0; 4096];
        let count = master.read(&mut bytes).unwrap();
        assert!(count > 0);
        output.push_str(&String::from_utf8_lossy(&bytes[..count]));
    }
    output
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
        let child = agburn_command(&home.0, &pricing)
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
        read_until(&mut self.master, expected)
    }

    fn key(&mut self, key: &[u8]) {
        self.master.write_all(key).unwrap();
    }

    fn quit(mut self, key: &[u8]) {
        self.key(key);
        self.until(EXIT_SCREEN);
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
fn refresh_during_collection_is_ignored_and_quit_reaps_child() {
    let mut watch = Watch::start(
        r#"echo $$ >> "$HOME/pid"
while :; do :; done"#,
        &[],
    );
    watch.until("Refreshing");
    let path = watch.home.0.join("pid");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(WAIT.tv_sec as u64);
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
