use super::{TempDir, agburn_command, write_exec};
use rustix::{event, pty, termios};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::process::Child;
use unicode_width::UnicodeWidthStr;

fn pipe_columns(line: &str) -> Vec<usize> {
    line.match_indices(" | ")
        .map(|(index, _)| line[..index].width())
        .collect()
}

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
        Self::terminal(script, args, "1", "0;15")
    }

    fn terminal(script: &str, args: &[&str], no_color: &str, colors: &str) -> Self {
        let home = TempDir::new("interactive");
        Self::terminal_for((home, "codex"), script, args, no_color, colors)
    }

    fn terminal_for(
        (home, agent): (TempDir, &str),
        script: &str,
        args: &[&str],
        no_color: &str,
        colors: &str,
    ) -> Self {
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
            .env("NO_COLOR", no_color)
            .env("COLORTERM", "truecolor")
            .env("COLORFGBG", colors)
            .env("TERM", "xterm-256color")
            .args(["--watch", "-a", agent])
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

    fn table(script: &str, args: &[&str]) -> Self {
        let mut watch = Self::start(script, args);
        watch.until("q Quit");
        watch.key(b"3");
        watch
    }

    fn until(&mut self, expected: &str) -> String {
        self.until_count(expected, 1)
    }

    fn until_count(&mut self, expected: &str, count: usize) -> String {
        let mut output = Vec::new();
        let deadline = deadline();
        while String::from_utf8_lossy(&output).matches(expected).count() < count {
            assert!(
                std::time::Instant::now() < deadline,
                "waiting for {expected}: {}",
                String::from_utf8_lossy(&output)
            );
            let mut fds = [event::PollFd::new(&self.master, event::PollFlags::IN)];
            assert_ne!(
                event::poll(&mut fds, Some(&WAIT)).unwrap(),
                0,
                "waiting for {expected}: {}",
                String::from_utf8_lossy(&output)
            );
            let mut bytes = [0; 4096];
            let count = self.master.read(&mut bytes).unwrap();
            assert!(count > 0);
            output.extend_from_slice(&bytes[..count]);
        }
        String::from_utf8_lossy(&output).into_owned()
    }

    fn resize(&self, width: u16, height: u16) {
        let mut size = termios::tcgetwinsize(&self.slave).unwrap();
        size.ws_col = width;
        size.ws_row = height;
        termios::tcsetwinsize(&self.slave, size).unwrap();
    }

    fn key(&mut self, key: &[u8]) {
        self.master.write_all(key).unwrap();
    }

    fn select(&mut self, key: &[u8], cost: &str) -> String {
        self.key(key);
        let mut frame = self.until("> ");
        if !frame
            .lines()
            .any(|line| line.starts_with("> ") && line.contains(cost))
        {
            frame.push_str(&self.until(cost));
        }
        assert!(frame.contains("UPDATED"));
        let cursor = frame.lines().find(|line| line.starts_with("> ")).unwrap();
        assert!(cursor.contains(cost), "{cursor}");
        frame
    }

    fn quit(mut self, key: &[u8]) {
        self.key(key);
        let frame = self.until("Stopped.");
        assert!(frame.contains("\x1b[0m\x1b[?25h\x1b[?1049l"));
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

#[test]
fn switching_from_a_subagent_during_refresh_keeps_the_parent_across_views() {
    let script = r#"mkdir -p "$HOME/.codex/sessions"
echo '{"type":"session_meta","payload":{"id":"worker","source":{"subagent":{"thread_spawn":{"parent_thread_id":"root"}}}}}' > "$HOME/.codex/sessions/rollout-worker.jsonl"
echo run >> "$HOME/calls"
if test -f "$HOME/failed"; then
  echo '[{"agent":"codex","period":"root","totalCost":2},
  {"agent":"codex","period":"worker","totalCost":3,"modelBreakdowns":[{"modelName":"new-model","cost":3}]},
  {"agent":"codex","period":"other","totalCost":8}]'
elif test -f "$HOME/first"; then
  while test -f "$HOME/pending"; do :; done
  touch "$HOME/failed"
  echo failed >&2
  exit 1
else
  touch "$HOME/first" "$HOME/pending"
  echo '[{"agent":"codex","period":"root","totalCost":2},
  {"agent":"codex","period":"worker","totalCost":3,"modelBreakdowns":[{"modelName":"old-model","cost":3}]},
  {"agent":"codex","period":"other","totalCost":1}]'
fi"#;
    let mut watch = Watch::start(script, &["--by-model"]);
    watch.until("Cache hit");
    watch.select(b"s", "$5.000");
    watch.select(b"\x1b[C", "$3.000");
    watch.key(b"r");
    watch.until("Refreshing");
    watch.key(b"2");
    // The pending subagent frame can also contain two untitled rows.
    let dashboard = watch.until("$1.000");
    assert!(dashboard.contains("Refreshing") && dashboard.contains("2 sessions"));
    assert!(dashboard.contains("$6.000") && dashboard.contains("TOTAL ↓"));
    assert!(
        dashboard
            .lines()
            .any(|line| line.starts_with("> ") && line.contains("$5.000"))
    );
    fs::remove_file(watch.home.0.join("pending")).unwrap();
    watch.until(": failed");
    watch.key(b"3");
    let failed = watch.until("old-model");
    assert!(failed.contains("Error:") && failed.contains("$5.000"));
    watch.key(b"2");
    watch.until_count("(untitled)", 2);
    watch.key(b"r");
    let mut refreshed = watch.until("$13.000");
    // Drain this frame before switching views, even when the PTY splits the write.
    if !refreshed
        .rsplit("\x1b[2J")
        .next()
        .unwrap()
        .contains("q Quit")
    {
        refreshed.push_str(&watch.until("q Quit"));
    }
    let refreshed = refreshed.rsplit("\x1b[2J").next().unwrap();
    assert!(!refreshed.contains("Refreshing") && !refreshed.contains("Error:"));
    watch.key(b"3");
    let table = watch.until("q Quit");
    assert!(
        table.contains("new-model") && table.contains("↓ TOTAL") && !table.contains("old-model")
    );
    assert!(table.find("$8.000").unwrap() < table.find("> codex").unwrap());
    assert!(
        table
            .lines()
            .any(|line| line.starts_with("> ") && line.contains("$5.000"))
    );
    watch.key(b"1");
    let explorer = watch.until("q Quit");
    assert!(
        explorer
            .lines()
            .any(|line| line.starts_with("> ") && line.contains("$5.000"))
    );
    watch.key(b"\x1b[C");
    // The model name follows Cache hit and can arrive in a separate PTY read.
    let subagent = watch.until("q Quit");
    assert!(
        subagent.contains("new-model") && subagent.contains("SUBAGENT COST $3.000"),
        "{subagent}"
    );
    assert_eq!(
        fs::read_to_string(watch.home.0.join("calls")).unwrap(),
        "run\nrun\nrun\n"
    );
    watch.quit(b"q");
}

#[test]
fn dashboard_groups_selected_roots_across_views_and_keeps_them_on_failure() {
    let script = r#"if test -f "$HOME/once"; then echo failed >&2; exit 1; fi
touch "$HOME/once"
echo '[{"agent":"codex","period":"a","totalCost":1,"lastActivity":"2025-01-04T00:00:00Z"},
{"agent":"claude","period":"b","totalCost":3,"lastActivity":"2025-01-03T00:00:00Z"},
{"agent":"codex","period":"c","totalCost":2,"lastActivity":"2025-01-02T00:00:00Z"},
{"agent":"antigravity","period":"d","totalCost":4,"lastActivity":"2025-01-01T00:00:00Z"},
{"agent":"codex","period":"e","totalCost":50,"lastActivity":"2024-12-31T00:00:00Z"}]'"#;
    let mut watch = Watch::start(script, &["-a", "all", "--since", "2024-01-01", "-n", "4"]);
    let explorer = watch.until("q Quit");
    watch.key(b"3");
    let table = watch.until("q Quit");
    for frame in [explorer, table] {
        for cost in ["$1.000", "$2.000", "$3.000", "$4.000"] {
            assert!(frame.contains(cost), "{frame}");
        }
        assert!(!frame.contains("$50.000"));
    }
    watch.key(b"2");
    let dashboard = watch.until("q Quit");
    assert!(
        dashboard.contains("4 sessions") && dashboard.contains("$10.000"),
        "{dashboard}"
    );
    assert!(dashboard.contains("[2 Dashboard]") && dashboard.contains("Enter Details"));
    assert!(dashboard.contains("s Sort  r Refresh  q Quit"));
    assert!(dashboard.contains("2024-01-01") && dashboard.contains("limit 4"));
    for (agent, share) in [
        ("codex", "30.0%"),
        ("claude", "30.0%"),
        ("antigravity", "40.0%"),
    ] {
        assert!(
            dashboard
                .lines()
                .any(|line| line.contains(agent) && line.contains(share) && line.contains('█'))
        );
    }
    watch.key(b"r");
    let error = watch.until(": failed");
    if !error.rsplit(": failed").next().unwrap().contains("q Quit") {
        watch.until("q Quit");
    }
    watch.key(b"s");
    let failed = watch.until("q Quit");
    let failed = failed.rsplit("\x1b[2J").next().unwrap();
    assert!(failed.contains("Error:") && failed.contains("$10.000"));
    assert!(
        failed.contains("TOTAL ↓")
            && failed
                .lines()
                .any(|line| line.starts_with("> codex") && line.contains("$1.000"))
    );
    watch.quit(b"q");
}

#[test]
fn dashboard_keeps_selection_and_summary_on_small_pages_and_detail_return() {
    let mut watch = Watch::start(SESSIONS, &[]);
    watch.until("Cache hit");
    watch.key(b"2");
    watch.until_count("(untitled)", 5);
    watch.resize(60, 5);
    watch.key(b"\x1b[B");
    let mut frame = watch.until("2 of 5");
    if !frame.contains("$2.000") {
        frame.push_str(&watch.until("$2.000"));
    }
    let frame = frame.rsplit("\x1b[2J").next().unwrap();
    assert!(
        frame.contains("$15.000") && frame.contains("> codex"),
        "{frame}"
    );
    assert!(frame.lines().all(|line| line.width() <= 60));
    watch.resize(120, 24);
    watch.key(b"\r");
    watch.until("Cache hit");
    watch.key(b"\x1b");
    let back = watch.until_count("(untitled)", 5);
    assert!(back.contains("Dashboard") && back.contains("$15.000"));
    assert!(
        back.lines()
            .any(|line| line.starts_with("> ") && line.contains("$2.000"))
    );
    watch.quit(b"q");
}

#[test]
fn dashboard_keeps_last_good_report_when_finite_root_costs_overflow() {
    let script = format!(
        r#"if test -f "$HOME/once"; then
echo '[{{"agent":"codex","period":"a","totalCost":1e308}},{{"agent":"codex","period":"b","totalCost":1e308}}]'
else
touch "$HOME/once"
{REPORT}
fi"#
    );
    let mut watch = Watch::start(&script, &[]);
    watch.until("Cache hit");
    watch.key(b"2");
    watch.until("TOTAL");
    watch.key(b"r");
    let frames = watch.until_count("TOTAL", 2);
    let frame = frames.rsplit("\x1b[2J").next().unwrap();
    assert!(
        frame.contains("Error: selected cost sum is not finite")
            && frame.contains("1 session")
            && frame.contains("$2.000"),
        "{frame}"
    );
    watch.quit(b"q");
}

#[test]
fn dashboard_scales_large_finite_costs_before_filling_the_bar() {
    let script = r#"echo '[{"agent":"codex","period":"large","totalCost":1e308}]'"#;
    let mut watch = Watch::start(script, &[]);
    watch.until("q Quit");
    watch.resize(120, 24);
    watch.key(b"2");
    let frame = watch.until("q Quit");
    let bar = frame.lines().find(|line| line.contains("100.0%"));
    let bar = bar.unwrap_or_else(|| panic!("no spend bar: {frame:?}"));
    assert!(bar.contains("$1.000e308"));
    assert!(bar.contains('█') && bar.width() <= 120);
    watch.quit(b"q");
}

#[test]
fn dashboard_uses_no_token_share_for_free_sessions() {
    let script = r#"echo '[{"agent":"codex","period":"free","totalCost":0,"inputTokens":10}]'"#;
    let mut watch = Watch::start(script, &[]);
    watch.until("Cache hit");
    watch.key(b"2");
    let frame = watch.until("TOTAL");
    assert!(frame.contains("1 session") && frame.contains("$0.000") && frame.contains("0.0%"));
    watch.quit(b"q");
}

#[test]
fn report_total_rounds_like_its_only_session() {
    let report = r#"echo '[{"agent":"codex","period":"sample","totalCost":0.0004999}]'"#;
    let mut watch = Watch::start(report, &[]);
    let frame = watch.until("q Quit");
    let mut rows = frame.rsplit("\x1b[2J").next().unwrap().lines();
    assert!(rows.nth(1).unwrap().starts_with("$0.001  1 session"));
    assert!(rows.any(|row| row.starts_with("> ") && row.contains("$0.001")));
    watch.quit(b"q");
}

#[test]
fn dashboard_shows_empty_window_only_after_success() {
    let mut watch = Watch::start("echo '[]'", &["--today"]);
    watch.until("no sessions");
    watch.key(b"2");
    let frame = watch.until("no sessions");
    assert!(frame.contains("0 sessions") && frame.contains("$0.000"));
    watch.quit(b"q");
}

#[test]
fn subagents_page_through_individual_models_and_restore_the_parent_viewport() {
    let script = r#"echo run >> "$HOME/calls"
mkdir -p "$HOME/.codex/sessions"
echo '{"id":"root","thread_name":"Review changes"}' > "$HOME/.codex/session_index.jsonl"
for id in worker leaf a; do
  parent=root
  if test "$id" = leaf; then parent=worker; fi
  echo '{"type":"session_meta","payload":{"id":"'"$id"'","source":{"subagent":{"thread_spawn":{"parent_thread_id":"'"$parent"'"}}}}}' > "$HOME/.codex/sessions/rollout-$id.jsonl"
done
echo '[{"agent":"codex","period":"root","totalCost":4},
{"agent":"codex","period":"worker","totalCost":2,"modelBreakdowns":[{"modelName":"alpha","cost":2}]},
{"agent":"codex","period":"worker","totalCost":1,"modelBreakdowns":[{"modelName":"beta","cost":1}]},
{"agent":"codex","period":"leaf","totalCost":2,"inputTokens":12,"firstActivity":"2025-01-01T00:00:00Z","lastActivity":"2025-01-01T00:10:00Z","modelBreakdowns":[{"modelName":"gamma","cost":2}]},
{"agent":"codex","period":"a","totalCost":1},
{"agent":"codex","period":"z","totalCost":11,"lastActivity":"2025-01-04T00:00:00Z"},
{"agent":"codex","period":"y","totalCost":12},
{"agent":"codex","period":"x","totalCost":13}]'"#;
    let mut watch = Watch::start(script, &["-n", "4"]);
    assert!(!watch.until("Cache hit").contains("→"));
    watch.resize(80, 5);
    watch.select(b"s", "$11.000");
    let root = watch.select(b"\x1b[B", "$10.000");
    assert!(root.contains("3–4 of 4 end") && root.contains("→ Subagents"));
    let subagent = watch.select(b"\x1b[C", "$2.000");
    for field in [
        "Review changes",
        "3 subagents",
        "SUBAGENT COST $6.000",
        "TOTAL $10.000",
        "33.3%",
    ] {
        assert!(subagent.contains(field), "{subagent}");
    }
    assert!(watch.select(b"\x1b[6~", "$3.000").contains("50.0%"));
    watch.select(b"\x1b[5~", "$2.000");
    watch.resize(120, 2);
    watch.key(b"\x1b[B");
    let short = watch.until("$3.000");
    assert!(
        short
            .lines()
            .any(|line| line.starts_with("> ") && line.contains("$3.000"))
    );
    assert!(!short.contains("3 subagents"));
    watch.key(b"\x1b[A");
    watch.until("$2.000");
    watch.resize(120, 24);
    watch.key(b"\r");
    let details = watch.until("Cache hit");
    assert!(details.contains("Esc Back | ↑↓ PgUp/Dn | q Quit"));
    assert!(details.contains("gamma") && details.contains("leaf"));
    assert!(details.contains("Input") && details.contains("12") && details.contains("10m"));
    watch.key(b"\r");
    watch.until("q Quit");
    watch.key(b"\x1b[B");
    let worker = watch.until("q Quit");
    assert!(worker.contains("alpha") && worker.contains("beta") && !worker.contains("gamma"));
    watch.resize(80, 5);
    let back = watch.select(b"\x1b[D", "$10.000");
    assert!(subagent.contains("←/Esc Back"));
    assert!(back.contains("3–4 of 4 end") && back.contains("TOTAL ↓"));
    watch.select(b"\x1b[C", "$2.000");
    watch.select(b"\x1b", "$10.000");
    watch.select(b"\x1b[C", "$2.000");
    watch.select(b"2", "$10.000");
    let calls = fs::read_to_string(watch.home.0.join("calls")).unwrap();
    assert_eq!(calls, "run\n");
    watch.quit(b"q");
}

#[test]
fn selection_falls_back_when_subagents_or_parent_disappear() {
    let script = r#"mkdir -p "$HOME/.codex/sessions"
for id in abcdefgh-a abcdefgh-b abcdefgh-c; do
  echo '{"type":"session_meta","payload":{"id":"'"$id"'","source":{"subagent":{"thread_spawn":{"parent_thread_id":"root"}}}}}' > "$HOME/.codex/sessions/rollout-$id.jsonl"
done
echo run >> "$HOME/calls"
case $(wc -l < "$HOME/calls" | tr -d ' ') in
1) echo '[{"agent":"codex","period":"abcdefgh-b","totalCost":0,"inputTokens":9},
{"agent":"codex","period":"abcdefgh-a","totalCost":0}]';;
2) echo '[{"agent":"codex","period":"abcdefgh-c","totalCost":5},
{"agent":"codex","period":"abcdefgh-b","totalCost":3}]';;
3) echo '[{"agent":"codex","period":"abcdefgh-c","totalCost":6}]';;
*) echo '[{"agent":"codex","period":"replacement","totalCost":7}]';;
esac"#;
    for parent in ["root", "replacement"] {
        let mut watch = Watch::start(&script.replace("replacement", parent), &[]);
        watch.until("Cache hit");
        watch.key(b"\x1b[C");
        let free = watch.until("Cache hit");
        assert!(
            free.lines()
                .any(|line| line.contains("Share of subagent cost")
                    && line.trim_end().ends_with('-'))
                && free.contains("#abcdefgh")
        );
        for id in ["abcdefgh-b", "abcdefgh-c"] {
            watch.key(b"r");
            let frames = watch.until_count("Cache hit", 2);
            let frame = frames.rsplit("\x1b[2J").next().unwrap();
            assert!(frame.contains("#abcdefgh") && frame.contains("Share of subagent cost"));
            watch.key(b"\r");
            assert!(watch.until("Cache hit").contains(id));
            watch.key(b"\r");
            watch.until("q Quit");
        }
        watch.key(b"r");
        let frames = watch.until_count("Cache hit", 2);
        let replacement = frames.rsplit("\x1b[2J").next().unwrap();
        assert!(
            replacement.contains(&parent[..parent.len().min(8)])
                && !replacement.contains("Share of subagent cost")
        );
        watch.quit(b"q");
    }
}

#[test]
fn detail_costs_align_across_mixed_precision() {
    let script = r#"mkdir -p "$HOME/.codex/sessions"
echo '{"type":"session_meta","payload":{"id":"subagent","source":{"subagent":{"thread_spawn":{"parent_thread_id":"parent"}}}}}' > "$HOME/.codex/sessions/rollout-subagent.jsonl"
echo '[{"agent":"codex","period":"parent","totalCost":0.555},{"agent":"codex","period":"subagent","totalCost":0.445}]'"#;
    let mut watch = Watch::start(script, &[]);
    for key in [b"".as_slice(), b"\r"] {
        watch.key(key);
        let frame = watch.until("Cache hit");
        assert!(frame.contains("Subagents") && frame.contains("1 →"));
        let details = frame.rsplit_once("codex  ").unwrap().1;
        let costs = if key.is_empty() {
            &["$0.555", "$0.445"][..]
        } else {
            &["$1.000", "$0.555", "$0.445"][..]
        };
        let ends = costs.iter().map(|&cost| {
            let line = details.lines().find(|line| line.contains(cost)).unwrap();
            line[..line.find(cost).unwrap()].width() + cost.len()
        });
        let ends = ends.collect::<Vec<_>>();
        assert!(ends.iter().all(|&end| end == ends[0]));
    }
    watch.key(b"2");
    let dashboard = watch.until("TOTAL");
    assert!(dashboard.contains("1 session") && dashboard.contains("$1.000"));
    watch.quit(b"q");
}

#[test]
fn table_bar_covers_only_the_total_with_a_wide_id() {
    let report = REPORT.replace("kept", "测试");
    let mut watch = Watch::terminal(&report, &[], "", "15;0");
    watch.until("Cache hit");
    for key in [b"3", b"m"] {
        watch.key(key);
        let frame = watch.until("(untitled)");
        assert!(frame.contains("m $2.000\x1b[48;2;"), "{frame}");
    }
    watch.quit(b"q");
}

#[test]
fn watch_uses_terminal_theme_and_resets_before_leaving() {
    for (colors, background) in [("0;15", "255;244;241"), ("15;0", "16;9;8")] {
        let mut watch = Watch::terminal(REPORT, &[], "", colors);
        let frame = watch.until("Cache hit");
        let (_, latest) = frame.rsplit_once("\x1b[2J").unwrap();
        let banner = latest.lines().next().unwrap();
        assert!(banner.contains("agburn") && banner.contains("\x1b[38;2;"));
        assert!(banner.contains(&format!("\x1b[48;2;{background}m")));
        assert!(frame.contains("▸ \x1b[") && frame.contains("codex"));
        watch.quit(b"q");
    }
}

#[test]
fn codex_exec_details_show_the_claude_launcher_only_in_all_agent_watch() {
    for agent in ["all", "codex"] {
        let home = TempDir::new("codex-launch");
        let script = r#"mkdir -p "$HOME/.claude/projects/repo" "$HOME/.codex/sessions"
echo '{"type":"assistant","timestamp":"2026-01-01T00:00:00Z","cwd":"/work/repo","message":{"content":[{"type":"tool_use","name":"Bash","id":"call","input":{"command":"codex exec sample"}}]}}
{"type":"user","timestamp":"2026-01-01T00:00:03Z","message":{"content":[{"type":"tool_result","tool_use_id":"call"}]}}' > "$HOME/.claude/projects/repo/parent.jsonl"
echo '{"type":"session_meta","payload":{"id":"child","source":"exec","cwd":"/work/repo","timestamp":"2026-01-01T00:00:02Z"}}' > "$HOME/.codex/sessions/child.jsonl"
echo '[{"agent":"codex","sessionId":"child","totalCost":1}]'"#;
        let mut watch = Watch::terminal_for((home, agent), script, &[], "1", "0;15");
        watch.until("q Quit");
        watch.key(b"\r");
        let details = watch.until("Cache hit");
        assert_eq!(details.contains("Launched by  claude"), agent == "all");
        watch.quit(b"q");
    }
}

#[test]
fn details_show_only_a_unique_launcher_from_a_background_subagent_command() {
    let home = TempDir::new("launcher");
    let subagents = home.0.join(".claude/projects/repo/parent/subagents");
    fs::create_dir_all(&subagents).unwrap();
    fs::write(
        subagents.parent().unwrap().with_extension("jsonl"),
        r#"{"type":"custom-title","customTitle":"Build sample"}"#,
    )
    .unwrap();
    fs::write(subagents.join("agent-one.jsonl"), r#"{"type":"assistant","timestamp":"2026-01-01T00:00:00Z","cwd":"/work/repo","message":{"content":[{"type":"tool_use","name":"Bash","id":"call","input":{"command":"run","run_in_background":true}}]}}
{"type":"user","timestamp":"2026-01-01T00:00:01Z","message":{"content":[{"type":"tool_result","tool_use_id":"call"}]},"toolUseResult":{"backgroundTaskId":"job"}}
{"type":"user","timestamp":"2026-01-01T00:00:03Z","message":{"content":"<task-notification>\n<task-id>job</task-id>\n<tool-use-id>call</tool-use-id>\n<status>completed</status>\n</task-notification>"}}"#).unwrap();
    let conversations = home.0.join(".gemini/antigravity-cli/conversations");
    fs::create_dir_all(&conversations).unwrap();
    let db = rusqlite::Connection::open(conversations.join("child.db")).unwrap();
    db.execute_batch(
        "CREATE TABLE trajectory_meta (source INTEGER);
        INSERT INTO trajectory_meta VALUES (17);
        CREATE TABLE trajectory_metadata_blob (id TEXT, data BLOB);",
    )
    .unwrap();
    // Field 2 is a protobuf timestamp, field 7 a workspace URI.
    let blob = b"\x12\x06\x08\x82\xf2\xd6\xca\x06\x3a\x11file:///work/repo";
    db.execute(
        "INSERT INTO trajectory_metadata_blob VALUES ('meta', ?1)",
        [blob.as_slice()],
    )
    .unwrap();
    drop(db);
    let script = r#"echo '[{"agent":"antigravity","sessionId":"child","totalCost":1},{"agent":"claude","sessionId":"parent","totalCost":2}]'"#;
    let mut watch = Watch::terminal_for((home, "all"), script, &[], "1", "0;15");
    let roots = watch.until("q Quit");
    assert!(!roots.contains("Launched by"));
    assert!(roots.contains("$3.000"));
    watch.key(b"\r");
    let details = watch.until("Cache hit");
    assert!(
        details.contains("Launched by  claude  Build sample"),
        "{details}"
    );
    assert!(details.contains("Source: Antigravity CLI"));
    assert!(
        details
            .lines()
            .any(|line| line.starts_with("Total") && line.ends_with("$1.000"))
    );
    watch.quit(b"q");
}

#[test]
fn explorer_opens_both_antigravity_subagents_and_counts_each_cost_once() {
    let home = TempDir::new("antigravity-explorer");
    let conversations = home.0.join(".gemini/antigravity/conversations");
    fs::create_dir_all(&conversations).unwrap();
    let parent = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
    let first = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb";
    let second = "cccccccc-cccc-cccc-cccc-cccccccccccc";
    for id in [parent, first, second] {
        let db = rusqlite::Connection::open(conversations.join(format!("{id}.db"))).unwrap();
        db.execute_batch("CREATE TABLE trajectory_metadata_blob (data BLOB);")
            .unwrap();
        db.execute(
            "INSERT INTO trajectory_metadata_blob VALUES (?1)",
            [format!("\x32\x24{id}").as_bytes()],
        )
        .unwrap();
    }
    let db = rusqlite::Connection::open(conversations.join(format!("{parent}.db"))).unwrap();
    db.execute_batch("CREATE TABLE steps (step_type INTEGER, step_payload BLOB);")
        .unwrap();
    for (server, session) in [
        ("telra_workers", first),
        ("telra_bus_0123456789abcdef", second),
        ("telra_bus_other", "dddddddd-dddd-dddd-dddd-dddddddddddd"),
    ] {
        let payload = format!(
            r#"{{"Arguments":{{}},"ServerName":"{server}","ToolName":"spawn_worker"}}
{{"worker_id":"one","conversation_id":"{parent}","session_id":"{session}"}}"#
        );
        db.execute("INSERT INTO steps VALUES (132, ?1)", [payload.as_bytes()])
            .unwrap();
    }
    drop(db);
    let script = format!(
        r#"echo '[{{"sessionId":"{parent}","totalCost":1.0}},
{{"sessionId":"{first}","totalCost":0.1}},
{{"sessionId":"{second}","totalCost":0.2}}]'"#
    );
    let mut watch = Watch::terminal_for((home, "antigravity"), &script, &[], "1", "0;15");
    let roots = watch.until("q Quit");
    assert!(
        roots.contains("SUBAGENTS") && roots.contains("2 →"),
        "{roots}"
    );
    let row = roots
        .lines()
        .find(|line| line.contains("#aaaaaaaa"))
        .unwrap();
    assert!(row.split('│').map(str::trim).any(|field| field == "+2"));
    assert!(row.contains("$1.300") && roots.contains("1 session"));
    assert!(!roots.contains("#bbbbbbbb") && !roots.contains("#cccccccc"));
    for (label, amount) in [("Main", "$1.000"), ("Subagents  2 →", "$0.300")] {
        assert!(
            roots
                .lines()
                .any(|line| line.contains(label) && line.contains(amount)),
            "{roots}"
        );
    }
    watch.key(b"\r");
    let details = watch.until("Cache hit");
    assert!(
        details
            .lines()
            .any(|line| line.contains("Subagents  2 →") && line.ends_with("$0.300"))
    );
    watch.key(b"\x1b");
    watch.until("q Quit");
    watch.key(b"\x1b[C");
    let subagents = watch.until("q Quit");
    assert!(subagents.contains("Share of subagent cost"));
    assert!(subagents.contains("$0.100") && subagents.contains("$0.200"));
    watch.quit(b"q");
}

#[test]
fn explorer_groups_the_preview_and_keeps_full_identity_in_details() {
    const REPORT: &str = r#"mkdir -p "$HOME/.codex/sessions"
echo '{"type":"session_meta","payload":{"id":"subagent","source":{"subagent":{"thread_spawn":{"parent_thread_id":"c7a129be-parent"}}}}}' > "$HOME/.codex/sessions/rollout-subagent.jsonl"
echo '[{"agent":"codex","period":"c7a129be-parent","firstActivity":"2025-01-02T13:10:00Z","lastActivity":"2025-01-02T16:43:00Z","totalCost":3,"inputTokens":100,"cacheReadTokens":900,"modelBreakdowns":[{"modelName":"alpha","cost":3,"inputTokens":100,"cacheReadTokens":900}]},{"agent":"codex","period":"subagent","totalCost":1,"modelBreakdowns":[{"modelName":"beta","cost":1}]}]'"#;
    const WIDTH: u16 = 120;
    const HEIGHT: u16 = 26;
    for (colors, accent, track) in [
        ("0;15", "144;49;26", "209;197;194"),
        ("15;0", "240;150;127", "51;43;42"),
    ] {
        let mut watch = Watch::terminal(REPORT, &[], "", colors);
        watch.until("q Quit");
        watch.resize(WIDTH, HEIGHT);
        watch.key(b"1");
        let frame = watch.until("q Quit");
        let lines: Vec<_> = frame
            .rsplit("\x1b[2J")
            .next()
            .unwrap()
            .lines()
            .filter_map(|line| line.rsplit_once('│').map(|(_, panel)| panel))
            .collect();
        let identity = lines
            .iter()
            .position(|line| line.contains("#c7a129be"))
            .unwrap();
        let panel = &lines[identity..];
        assert!(!panel[0].contains("parent"));
        for blank in [1, 4, 8, 12] {
            assert!(panel[blank].contains("    "), "{panel:?}");
        }
        assert!(panel[2].contains("Main") && panel[2].contains("$3.000"));
        assert!(
            panel[3].contains("Subagents")
                && panel[3].contains(accent)
                && panel[3].contains("$1.000")
        );
        assert!(panel[9].contains("Started") && !panel[9].contains("01-02"));
        assert!(panel[11].contains("Cache hit") && panel[11].contains(accent));
        assert!(panel[13].contains("Model breakdown"));
        assert!(panel[14].contains("75%") && panel[15].contains("25%"));
        assert!(panel[15].contains(&format!("{track}m██████")));
        watch.key(b"\r");
        let details = watch.until("Cache hit");
        assert!(details.contains("c7a129be-parent") && details.contains("01-02"));
        watch.key(b"\r");
        watch.until("q Quit");
        watch.key(b"\x1b[C");
        assert!(watch.until("q Quit").contains("Share of subagent cost"));
        watch.quit(b"q");
    }
}

#[test]
fn explorer_paints_pane_edges_and_unused_rows_across_resize() {
    const TALL: u16 = 24;
    const FIVE_ROWS: u16 = 10;
    const BREAKPOINT: u16 = 120;
    const LIST_COLUMNS: usize = 79;
    for (colors, background, surface, selection) in [
        ("0;15", "255;244;241", "255;255;255", "239;210;202"),
        ("15;0", "16;9;8", "28;20;18", "47;29;25"),
    ] {
        let mut watch = Watch::terminal(SESSIONS, &[], "", colors);
        watch.until("q Quit");
        let list = format!("\x1b[48;2;{background}m");
        let inspector = format!("\x1b[48;2;{surface}m");
        for (width, height) in [
            (BREAKPOINT, TALL),
            (BREAKPOINT - 1, TALL),
            (BREAKPOINT, FIVE_ROWS),
        ] {
            watch.resize(width, height);
            watch.key(b"1");
            let frame = watch.until("q Quit");
            let frame = frame.rsplit("\x1b[2J").next().unwrap();
            let rows: Vec<_> = frame
                .lines()
                .filter(|line| line.contains('│') && line.contains(&inspector))
                .collect();
            if width < BREAKPOINT {
                assert!(rows.is_empty());
                let title = frame
                    .lines()
                    .find(|line| line.contains("(untitled)") && line.starts_with(&inspector))
                    .unwrap();
                assert!(title.ends_with(" \x1b[0m"));
                continue;
            }
            for row in &rows {
                let (left, right) = row.rsplit_once('│').unwrap();
                assert!(
                    left.ends_with(' ') && left.rfind(&list) > left.rfind("\x1b[0m"),
                    "{left:?}"
                );
                assert!(right.starts_with(&format!("{inspector} ")), "{right}");
            }
            let last = rows.last().unwrap();
            assert!(last.starts_with(&list), "{last}");
            if height == TALL {
                assert!(last.starts_with(&format!("{list}{}", " ".repeat(LIST_COLUMNS))));
            } else {
                assert!(last.contains("codex"));
            }
            let selected = rows.iter().find(|line| line.contains("▸ ")).unwrap();
            let tint = format!("\x1b[48;2;{selection}m");
            assert!(selected.starts_with(&tint));
            assert!(selected.contains("▸ ") && selected.contains("\x1b[1;38;2;"));
            assert!(selected.contains("1.000"), "{selected}");
        }
        watch.quit(b"q");
    }
}

#[test]
fn views_share_the_report_header_and_highlight_only_the_active_tab() {
    for (colors, accent) in [("0;15", "144;49;26"), ("15;0", "240;150;127")] {
        let mut watch = Watch::terminal(SESSIONS, &[], "", colors);
        watch.until("q Quit");
        for width in [60, 120, 160] {
            watch.resize(width, 24);
            for (key, tab) in [
                (b"1", "1 Explorer"),
                (b"2", "2 Dashboard"),
                (b"3", "3 Table"),
            ] {
                watch.key(key);
                let frame = watch.until("q Quit");
                let frame = frame.rsplit("\x1b[2J").next().unwrap();
                let mut lines = frame.lines();
                let header = lines.next().unwrap();
                let active = format!("\x1b[1;48;2;{accent}m");
                assert_eq!(header.matches(&active).count(), 1);
                assert!(
                    header
                        .split_once(&active)
                        .unwrap()
                        .1
                        .contains(&format!(" {tab} "))
                );
                let summary = lines.next().unwrap();
                assert!(summary.contains(&format!("\x1b[1;38;2;{accent}m$15.000")));
                assert!(summary.contains("5 sessions · all time"));
                let footer = frame.lines().last().unwrap();
                assert!(footer.contains(&format!("\x1b[1;38;2;{accent}m↑")));
                assert_eq!(
                    lines.next().unwrap().matches('━').count(),
                    usize::from(width)
                );
                let cursor = if key == b"3" { "> " } else { "▸ " };
                assert!(frame.contains(cursor) && frame.contains(" Details"));
                assert_eq!(frame.contains(" MODEL off"), key == b"3");
            }
        }
        watch.quit(b"q");
    }
}

#[test]
fn compact_hints_keep_views_and_quit_visible() {
    let mut watch = Watch::start(SESSIONS, &[]);
    watch.until("q Quit");
    watch.resize(80, 24);
    watch.key(b"3");
    let frame = watch.until("q Quit");
    assert!(!frame.contains("\x1b[38;") && !frame.contains("\x1b[48;"));
    for hint in ["1 Explorer", "2 Dashboard", "3 Table", "q Quit"] {
        assert!(frame.contains(hint), "{frame}");
    }
    let timestamp = frame
        .rsplit("\x1b[2J")
        .next()
        .unwrap()
        .split_whitespace()
        .find(|word| word.contains(':'))
        .unwrap();
    watch.key(b"r");
    let pending = watch.until("$5.000");
    let pending = pending.rsplit("\x1b[2J").next().unwrap();
    assert!(
        pending.contains("Refreshing") && pending.contains(timestamp),
        "{pending}"
    );
    watch.until("$5.000");
    watch.quit(b"q");
}

#[test]
fn explorer_selection_changes_model_usage_without_collecting_again() {
    let script = r#"echo run >> "$HOME/calls"
echo '[{"agent":"codex","period":"first","lastActivity":"2025-01-02T00:00:00Z","totalCost":3,"modelBreakdowns":[
{"modelName":"beta","cost":1},{"modelName":"alpha","cost":2}]},
{"agent":"codex","period":"second","totalCost":1,"modelBreakdowns":[{"modelName":"gamma","cost":1}]}]'"#;
    let mut watch = Watch::terminal(script, &[], "", "15;0");
    let frame = watch.until("q Quit");
    assert!(frame.contains("alpha") && frame.contains("beta"), "{frame}");
    assert!(frame.contains("67%") && frame.contains("33%"), "{frame}");
    assert!(frame.find("Cache hit") < frame.find("Model breakdown"));
    assert!(frame.find("Main") < frame.find("Input"));
    watch.key(b"\x1b[B");
    let frame = watch.until("q Quit");
    let single = frame.lines().find(|line| line.contains("gamma")).unwrap();
    assert!(single.contains("168;160;158mModel") && single.contains("238;230;228mgamma"));
    assert!(!frame.contains("alpha"));
    watch.resize(80, 24);
    watch.key(b"\x1b[A");
    let stacked = watch.until("q Quit");
    let bar = stacked.lines().find(|line| line.contains("alpha")).unwrap();
    let track = bar.matches('█').count();
    assert!(track > 40, "{bar}");
    watch.key(b"\x1b[B");
    watch.until("q Quit");
    watch.key(b"\r");
    assert!(watch.until("Cache hit").contains("Model  gamma"));
    assert_eq!(
        fs::read_to_string(watch.home.0.join("calls")).unwrap(),
        "run\n"
    );
    watch.quit(b"q");
}

#[test]
fn explorer_and_table_share_selection_sort_and_model_preference() {
    let mut watch = Watch::start(SESSIONS, &["--by-model", "-p"]);
    let explorer = watch.until("q Quit");
    assert!(explorer.contains("Explorer") && !explorer.contains("SHARE"));
    watch.key(b"\x1b[B");
    watch.until("q Quit");
    watch.key(b"s");
    watch.until("q Quit");
    watch.key(b"2");
    let dashboard = watch.until("q Quit");
    assert!(dashboard.contains("TOTAL ↓"));
    watch.key(b"3");
    let table = watch.until("q Quit");
    assert!(table.contains("[3 Table]") && table.contains("m MODEL on"));
    assert!(table.contains("Table") && table.contains("SHARE") && table.contains("MODEL"));
    watch.key(b"m");
    watch.until("q Quit");
    watch.key(b"1");
    let list = watch.until("q Quit");
    assert!(list.contains("TOTAL ↓"));
    for frame in [dashboard, table, list] {
        assert!(frame.contains("$15.000  5 sessions · all time"));
        assert!(
            frame
                .lines()
                .any(|line| line.starts_with("> ") && line.contains("$2.000"))
        );
    }
    watch.key(b"m3");
    let back = watch.until("q Quit");
    assert!(back.contains("MODEL off") && back.contains("SHARE"));
    watch.quit(b"q");
}

#[test]
fn explorer_keeps_header_and_report_columns_through_refresh() {
    const WIDE: (u16, u16) = (120, 24);
    const NARROW: (u16, u16) = (60, 24);
    const COMPACT: (u16, u16) = (60, 8);
    let script = format!("while test -f \"$HOME/pending\"; do :; done\n{SESSIONS}");
    for (width, height) in [WIDE, NARROW, COMPACT] {
        let mut watch = Watch::start(&script, &[]);
        watch.until("q Quit");
        watch.resize(width, height);
        watch.key(b"1");
        let end = if height == WIDE.1 { "q Quit" } else { "$5.000" };
        let before = watch.until(end);
        let pending = watch.home.0.join("pending");
        fs::write(&pending, "").unwrap();
        watch.key(b"r");
        let during = watch.until(end);
        fs::remove_file(pending).unwrap();
        let after = watch.until(end);
        watch.quit(b"q");

        let mut columns = Vec::new();
        let mut previous = String::new();
        for (frame, busy) in [(&before, false), (&during, true), (&after, false)] {
            let frame = frame.rsplit("\x1b[2J").next().unwrap();
            let header = frame.lines().next().unwrap();
            assert_eq!(header.contains("Refreshing"), busy, "{header}");
            let clock = header
                .split_whitespace()
                .find(|word| word.contains(':'))
                .unwrap();
            if busy {
                assert_eq!(clock, previous);
            }
            previous = clock.to_owned();
            let row = frame.lines().find(|line| line.starts_with("> ")).unwrap();
            let column = |line: &str, label: &str| line.split_once(label).unwrap().0.width();
            let mut positions = vec![
                column(header, "Explorer"),
                column(header, clock),
                column(row, "$1.000"),
            ];
            if height == WIDE.1 {
                positions.extend([column(header, "Dashboard"), column(header, "Table")]);
            } else {
                positions.push(column(header, "of 5"));
            }
            columns.push(positions);
        }
        assert_eq!(columns[0], columns[1], "{width} columns");
        assert_eq!(columns[0], columns[2], "{width} columns");
    }
}

#[test]
fn explorer_places_the_inspector_by_width_during_refresh() {
    let now = chrono::Utc::now().to_rfc3339();
    let report = SESSIONS.replace(
        "\"period\":\"e\"",
        &format!(r#""period":"e","lastActivity":"{now}""#),
    );
    let script = format!(
        "if test -f \"$HOME/pending\"; then while test -f \"$HOME/pending\"; do :; done; fi\n{report}"
    );
    let mut watch = Watch::start(&script, &[]);
    watch.until("Cache hit");
    let pending = watch.home.0.join("pending");
    fs::write(&pending, "").unwrap();
    watch.key(b"r");
    watch.until("Cache hit");
    for width in [60, 80, 100, 119, 120, 160] {
        watch.resize(width, 24);
        watch.key(b"1");
        let frame = watch.until("Cache hit");
        let frame = frame.rsplit("\x1b[2J").next().unwrap();
        assert!(frame.contains("5 sessions") && frame.contains("$15.000"));
        assert!(frame.contains("1–") && frame.contains("of 5"));
        if width >= 80 {
            assert!(frame.contains("updated within 5m"));
        }
        assert!(frame.contains("Refreshing"), "{frame}");
        assert!(frame.lines().all(|line| line.width() <= usize::from(width)));
        let cursor = frame.lines().find(|line| line.starts_with("> ")).unwrap();
        assert!(cursor.contains("$1.000") && cursor.contains("(untitled)") && cursor.contains("●"));
        let pane = cursor
            .rsplit_once(" │ ")
            .filter(|(left, _)| left.contains("$1.000"));
        assert_eq!(pane.is_some(), width >= 120);
        if let Some((left, _)) = pane {
            assert!((65..=72).contains(&(left.width() * 100 / usize::from(width))));
        }
        assert!(
            frame.contains("Started") && frame.contains("Subagents") && frame.contains("Output")
        );
    }
    fs::remove_file(pending).unwrap();
    watch.until("Cache hit");
    watch.quit(b"q");
}

#[test]
fn full_details_wrap_wide_titles_and_return_to_the_same_session() {
    let mut watch = Watch::start(SESSIONS, &[]);
    watch.until("Cache hit");
    let metadata = watch.home.0.join(".codex");
    fs::create_dir_all(&metadata).unwrap();
    let title = format!("{} last word", "界".repeat(40));
    fs::write(
        metadata.join("session_index.jsonl"),
        format!("{{\"id\":\"d\",\"thread_name\":\"{title}\"}}\n{{\"id\":\"b\",\"thread_name\":\"{title}\"}}"),
    )
    .unwrap();
    watch.resize(60, 24);
    watch.key(b"r");
    watch.until_count("Cache hit", 2);
    watch.key(b"\x1b[B");
    watch.until("Cache hit");
    watch.key(b"\r");
    let details = watch.until("Cache hit");
    let details = details.rsplit("\x1b[2J").next().unwrap();
    assert!(
        details.contains("last word") && details.contains("codex") && details.contains("$2.000")
    );
    assert!(details.lines().all(|line| line.width() <= 60));
    watch.key(b"\x1b[D");
    assert!(watch.until("Cache hit").contains("> codex        界"));
    watch.key(b"\r");
    watch.until("Cache hit");
    watch.key(b"\x1b");
    let list = watch.until("Cache hit");
    assert!(
        list.lines()
            .any(|line| line.starts_with("> ") && line.contains("界") && line.contains("$2.000"))
    );
    watch.resize(80, 17);
    watch.key(b"\x1b[A");
    watch.until("Cache hit");
    watch.key(b"\x1b[B");
    watch.until("Cache hit");
    for (key, range) in [(b"\x1b[6~", "3–4 of 5"), (b"\x1b[5~", "1–2 of 5")] {
        watch.key(key);
        let page = watch.until("Cache hit");
        assert!(page.contains(range), "{page}");
    }
    watch.quit(b"q");
}

const REPORT: &str = r#"[ "$1" = session ] || exit 9
printf '[{"agent":"codex","period":"kept","totalCost":2,"modelBreakdowns":[{"modelName":"model-a","cost":2}]}]'"#;

#[test]
fn watch_marks_only_the_active_sort_column() {
    for args in [&[][..], &["-p"], &["--by-model"], &["--by-model", "-p"]] {
        let mut watch = Watch::table(&format!("echo run >> \"$HOME/runs\"\n{REPORT}"), args);
        for (step, active) in ["UPDATED", "TOTAL", "UPDATED"].into_iter().enumerate() {
            if step > 0 {
                watch.key(b"s");
            }
            let frame = watch.until("q Quit");
            let header = frame
                .lines()
                .find(|line| line.trim_start().starts_with("AGENT"))
                .unwrap();
            let row = frame
                .lines()
                .find(|line| line.contains("$2.000") && line.contains(" | "))
                .unwrap();
            assert_eq!(pipe_columns(header), pipe_columns(row));
            assert_eq!(header.contains("SHARE"), args.contains(&"-p"));
            assert_eq!(header.matches('↓').count(), 1);
            assert!(
                header
                    .split('|')
                    .any(|cell| cell.contains(active) && cell.contains('↓'))
            );
            assert!(frame.contains("Enter Details") && frame.contains("s Sort  r Refresh  q Quit"));
            assert!(!frame.contains("s updated") && !frame.contains("s cost"));
        }
        assert_eq!(
            fs::read_to_string(watch.home.0.join("runs")).unwrap(),
            "run\n"
        );
        watch.quit(b"q");
    }
}

#[test]
fn watch_model_pipes_align_across_toggles() {
    let report = r#"printf '[{"agent":"codex","period":"one","totalCost":2,"modelBreakdowns":[{"modelName":"solo","cost":2}]},{"agent":"codex","period":"two","totalCost":5,"modelBreakdowns":[{"modelName":"long-model","cost":4},{"modelName":"short","cost":1}]}]'"#;
    for args in [&["--by-model"][..], &["--by-model", "-p"]] {
        let mut watch = Watch::table(report, args);
        let initial = watch.until_count("(untitled)", 2);
        watch.key(b"m");
        let collapsed = watch.until_count("(untitled)", 2);
        watch.key(b"m");
        let expanded = watch.until_count("(untitled)", 2);
        let header = |frame: &str| {
            frame
                .lines()
                .rfind(|line| line.trim_start().starts_with("AGENT"))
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
            let model = header[..header.find("MODEL").unwrap()].width();
            let total_end = header[..header.find("TOTAL").unwrap()].width() + "TOTAL".len();
            assert_eq!(pipe_columns(&header).len(), pipe_columns(&plain).len() + 1);
            for (name, cost) in [
                ("solo", "$2.000"),
                ("2 models", "$5.000"),
                ("  long-model", "$4.000"),
                ("  short", "$1.000"),
            ] {
                let row = frame
                    .lines()
                    .find(|line| line.contains(name) && line.contains('|'))
                    .unwrap();
                assert_eq!(pipe_columns(row), pipe_columns(&header));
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
        watch.until_count("$2.000", 2);
        watch.key(b"m");
        let narrow = watch.until("$4.000");
        let narrow_header = header(&narrow);
        assert!(narrow_header.trim_end().ends_with("TOTAL"));
        let row = narrow
            .lines()
            .find(|line| line.contains("long-model"))
            .unwrap();
        assert_eq!(pipe_columns(row), pipe_columns(&narrow_header));
        assert!(row.trim_end().ends_with("$4.000"));
        watch.quit(b"q");
    }
}

#[test]
fn very_narrow_table_never_prints_a_partial_price() {
    let script = REPORT.replace(":2", ":123.45");
    let mut watch = Watch::start(&script, &["--by-model"]);
    watch.until("q Quit");
    watch.resize(42, 24);
    watch.key(b"3");
    let frame = watch.until("q Quit");
    let header = frame
        .lines()
        .find(|line| line.contains("UPDATED ↓"))
        .unwrap();
    let row = frame.lines().find(|line| line.starts_with("> ")).unwrap();
    assert!(
        header.contains("TOTAL") && row.contains("$123.450"),
        "{frame}"
    );
    assert_eq!(pipe_columns(header), pipe_columns(row));
    watch.quit(b"q");
}

#[test]
fn table_marks_titles_shortened_to_the_visible_column() {
    let script = format!(
        r#"mkdir -p "$HOME/.codex"
echo '{{"id":"kept","thread_name":"{}"}}' > "$HOME/.codex/session_index.jsonl"
{REPORT}"#,
        "界".repeat(40)
    );
    let mut watch = Watch::start(&script, &[]);
    watch.until("q Quit");
    watch.resize(160, 24);
    watch.key(b"3");
    let frame = watch.until("q Quit");
    let row = frame.lines().find(|line| line.starts_with("> ")).unwrap();
    assert!(row.ends_with('…') && row.width() <= 160, "{row}");
    watch.quit(b"q");
}

#[test]
fn narrow_table_keeps_cost_and_sort_with_wide_model_names() {
    let script = REPORT.replace("model-a", &"界".repeat(40));
    let mut watch = Watch::table(&script, &[]);
    watch.until("q Quit");
    watch.resize(60, 24);
    watch.key(b"m");
    let frame = watch.until("界");
    let header = frame
        .lines()
        .find(|line| line.contains("UPDATED ↓"))
        .unwrap();
    let row = frame.lines().find(|line| line.starts_with("> ")).unwrap();
    assert_eq!(pipe_columns(header), pipe_columns(row));
    assert!(header.ends_with("TOTAL") && row.ends_with("$2.000"));
    assert!(row.width() <= 60);
    watch.quit(b"q");
}

#[test]
fn toggle_uses_cached_unified_codex_rows() {
    let mut watch = Watch::table(&format!("echo run >> \"$HOME/runs\"\n{REPORT}"), &[]);
    watch.until("(untitled)");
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
    let mut watch = Watch::table(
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
    watch.until("$2.000");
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
    assert!(failed.contains("r Retry") && failed.contains("q Quit"));
    assert!(!failed.contains("no sessions"));
    watch.key(b"r");
    let retry = watch.until("no sessions in window yet");
    assert!(retry.contains("Refreshing"));
    assert!(!retry.contains("Error:"));
    watch.quit(b"q");
}

#[test]
fn pending_refresh_hides_the_refresh_key_in_narrow_footers() {
    let script = format!("while test -f \"$HOME/pending\"; do :; done\n{SESSIONS}");
    let mut watch = Watch::start(&script, &[]);
    watch.until("q Quit");
    fs::write(watch.home.0.join("pending"), "").unwrap();
    watch.key(b"r");
    watch.until("q Quit");
    for width in [40, 48] {
        watch.resize(width, 24);
        watch.key(b"1");
        let frame = watch.until("q Quit");
        let frame = frame.rsplit("\x1b[2J").next().unwrap();
        assert!(frame.contains("Refreshing"));
        let footer = frame.lines().last().unwrap();
        assert!(!footer.split_whitespace().any(|key| key == "r"), "{footer}");
    }
    watch.quit(b"q");
}

#[test]
fn animated_status_keeps_the_header_style_in_both_themes() {
    let script = r#"while ! test -f "$HOME/done"; do :; done"#;
    for (colors, background, accent) in [
        ("0;15", "255;244;241", "144;49;26"),
        ("15;0", "16;9;8", "240;150;127"),
    ] {
        let mut watch = Watch::terminal(script, &[], "", colors);
        let initial = watch.until("Loading first report");
        let style = format!("\x1b[48;2;{background}m\x1b[1;38;2;{accent}m");
        assert!(initial.contains(&format!("{style}Refreshing ")));
        watch.resize(24, 22);
        watch.key(b"1");
        let narrow = watch.until("Loading first report");
        assert!(
            narrow.contains(&format!("{style}Refreshing ")),
            "{narrow:?}"
        );
        let cursor = crossterm::cursor::MoveTo("Refreshing ".len() as u16, 0);
        let tick = watch.until(&cursor.to_string());
        let tick = tick.split_once(&cursor.to_string()).unwrap().1;
        let tick = if tick.contains("\x1b[0m") {
            tick.to_owned()
        } else {
            format!("{tick}{}", watch.until("\x1b[0m"))
        };
        assert!(tick.starts_with(&style), "{tick:?}");
        watch.quit(b"q");
    }
}

#[test]
fn quit_during_metadata_restores_terminal() {
    for key in [b"q", b"\x03"] {
        let home = TempDir::new("metadata");
        let index = home.0.join(".codex/session_index.jsonl");
        fs::create_dir_all(index.parent().unwrap()).unwrap();
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&index)
                .status()
                .unwrap()
                .success()
        );
        let mut watch = Watch::terminal_for((home, "codex"), "echo '[]'", &[], "1", "0;15");
        // The first write proves pricing finished and the index reader opened.
        // Keep a single line unfinished until the reader closes the pipe.
        let until = deadline();
        let mut writer = loop {
            let flags = rustix::fs::OFlags::WRONLY | rustix::fs::OFlags::NONBLOCK;
            match rustix::fs::open(&index, flags, rustix::fs::Mode::empty()) {
                Ok(fd) => break File::from(fd),
                Err(rustix::io::Errno::NXIO) => {
                    assert!(
                        watch.child.try_wait().unwrap().is_none(),
                        "watch exited before reading index"
                    );
                    assert!(
                        std::time::Instant::now() < until,
                        "waiting for index reader"
                    );
                    std::thread::yield_now();
                }
                Err(err) => panic!("opening index: {err}"),
            }
        };
        const INDEX_CHUNK: usize = 8192;
        let chunk = [b' '; INDEX_CHUNK];
        writer.write_all(b" ").unwrap();
        rustix::fs::fcntl_setfl(&writer, rustix::fs::OFlags::empty()).unwrap();
        let feed = std::thread::spawn(move || {
            loop {
                if let Err(error) = writer.write_all(&chunk) {
                    assert_eq!(error.kind(), std::io::ErrorKind::BrokenPipe);
                    return;
                }
            }
        });
        watch.quit(key);
        feed.join().unwrap();
    }
}

#[test]
fn refresh_during_collection_is_ignored_and_quit_reaps_child() {
    let script = r#"echo $$ >> "$HOME/pid"
while [ -e "$HOME/pid" ]; do :; done"#;
    let mut watch = Watch::start(script, &[]);
    let pending = watch.until("Collecting usage and session details");
    assert!(pending.contains("Loading first report"));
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
    watch.key(b"r3m");
    watch.until("MODEL on");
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
    let original = watch.until("Cache hit");
    assert!(original.find("$1.000").unwrap() < original.find("$2.000").unwrap());
    watch.key(b"s");
    let by_cost = watch.until("Cache hit");
    assert!(by_cost.find("$2.000").unwrap() < by_cost.find("$1.000").unwrap());
    assert!(by_cost.contains("$3.000"));
    assert!(
        !by_cost
            .lines()
            .any(|line| line.contains("codex") && line.contains("$3.000"))
    );
    watch.key(b"s");
    let by_update = watch.until("Cache hit");
    assert!(by_update.find("$1.000").unwrap() < by_update.find("$2.000").unwrap());
    watch.quit(b"q");
}

#[test]
fn scroll_keeps_header_and_clamps_at_both_ends() {
    let mut watch = Watch::start(&format!("echo run >> \"$HOME/runs\"\n{SESSIONS}"), &[]);
    assert!(watch.until("Cache hit").contains("1–5 of 5 all"));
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
    assert!(watch.select(b"\x1b[B", "$2.000").contains("1–2 of 5 top"));
    let middle = watch.select(b"\x1b[6~", "$4.000");
    assert!(middle.contains("3–4 of 5") && !middle.contains("$1.000"));
    for _ in 0..2 {
        assert!(watch.select(b"\x1b[B", "$5.000").contains("4–5 of 5 end"));
    }
    watch.select(b"\x1b[A", "$4.000");
    watch.select(b"\x1b[5~", "$2.000");
    watch.select(b"\x1b[A", "$1.000");
    watch.select(b"\x1b[A", "$1.000");
    assert_eq!(
        fs::read_to_string(watch.home.0.join("runs")).unwrap(),
        "run\n"
    );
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
    watch.until("Cache hit");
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
    for cost in ["$2.000", "$3.000", "$4.000", "$5.000"] {
        watch.key(b"\x1b[B");
        watch.until(cost);
    }
    watch.key(b"r");
    let retry = watch.until("$5.000");
    assert!(retry.contains("> codex"));
    assert!(retry.contains("Refreshing"));
    assert!(retry.contains(": failed"));
    assert!(!retry.contains("$4.000"));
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
    watch.until("Cache hit");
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
    watch.select(b"\x1b[B", "$2.000");
    watch.select(b"\x1b[6~", "$4.000");
    watch.select(b"\x1b[B", "$5.000");
    watch.key(b"r");
    let frame = watch.until("$6.000");
    assert!(frame.contains("Refreshing"));
    assert_eq!(frame.matches("4–5 of 5 end").count(), 2, "{frame}");
    assert!(frame.contains("$4.000"));
    assert!(!frame.contains("$1.000"));
    watch.key(b"r");
    let shorter = watch.until("$2.000");
    assert!(shorter.contains("> codex") && shorter.contains("1 of 1 all"));
    watch.quit(b"q");
}

#[test]
fn selection_follows_full_id_through_sort_and_refresh() {
    let script = r#"if [ -f "$HOME/once" ]; then
printf '[{"agent":"codex","period":"abcdefgh-b","totalCost":7},{"agent":"codex","period":"abcdefgh-a","totalCost":8}]'
else
touch "$HOME/once"
printf '[{"agent":"codex","period":"abcdefgh-c","totalCost":1},{"agent":"codex","period":"abcdefgh-b","totalCost":1},{"agent":"codex","period":"abcdefgh-a","totalCost":3}]'
fi"#;
    let mut watch = Watch::table(script, &[]);
    watch.until_count("(untitled)", 3);
    watch.select(b"\x1b[B", "$1.000");
    let sorted = watch.select(b"s", "$1.000");
    assert!(sorted.find("$1.000").unwrap() < sorted.find("> codex").unwrap());
    watch.key(b"r");
    watch.until("Refreshing");
    assert!(
        watch
            .until("$7.000")
            .lines()
            .any(|line| line.starts_with("> ") && line.contains("$7.000"))
    );
    watch.quit(b"q");
}

#[test]
fn same_id_across_agents_stays_distinct_until_empty() {
    let script = r#"if [ -f "$HOME/once" ]; then
printf '[]'
else
touch "$HOME/once"
printf '[{"agent":"claude","period":"shared","totalCost":1},{"agent":"codex","period":"shared","totalCost":2}]'
fi"#;
    let mut watch = Watch::table(script, &["-a", "all"]);
    watch.until_count("(untitled)", 2);
    watch.select(b"\x1b[B", "$2.000");
    assert!(watch.select(b"s", "$2.000").contains("> codex"));
    watch.key(b"r");
    watch.until("no sessions");
    watch.key(b"\x1b[B");
    assert!(!watch.until("no sessions").contains("> "));
    watch.quit(b"q");
}

#[test]
fn down_shows_the_whole_selected_group_when_it_fits() {
    let script = r#"printf '[{"agent":"codex","period":"b","totalCost":1},{"agent":"codex","period":"a","totalCost":5,"modelBreakdowns":[{"modelName":"first","cost":3},{"modelName":"last","cost":2}]}]'"#;
    let mut watch = Watch::table(script, &["--by-model"]);
    watch.until("last");
    termios::tcsetwinsize(
        &watch.slave,
        termios::Winsize {
            ws_row: 6,
            ws_col: 110,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    watch.key(b"\x1b[B");
    let frame = watch.until("last");
    assert!(frame.contains("> codex") && frame.contains("first"));
    watch.quit(b"q");
}

#[test]
fn page_down_enters_a_large_middle_group() {
    let script = r#"printf '[{"agent":"codex","period":"c","totalCost":1},{"agent":"codex","period":"b","totalCost":6,"modelBreakdowns":[{"modelName":"one","cost":2},{"modelName":"two","cost":1.5},{"modelName":"three","cost":1.25},{"modelName":"four","cost":0.75},{"modelName":"five","cost":0.4},{"modelName":"six","cost":0.1}]},{"agent":"codex","period":"a","totalCost":2}]'"#;
    let mut watch = Watch::table(script, &["--by-model"]);
    watch.until("six");
    termios::tcsetwinsize(
        &watch.slave,
        termios::Winsize {
            ws_row: 6,
            ws_col: 110,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    watch.key(b"m");
    watch.until("$6.000");
    watch.key(b"m");
    watch.until("one");
    for model in ["three", "five", "six"] {
        watch.key(b"\x1b[6~");
        assert!(watch.until(model).contains("> codex"));
    }
    watch.select(b"\x1b[6~", "$2.000");
    watch.quit(b"q");
}

#[test]
fn paging_covers_sessions_before_an_expanded_group() {
    let report = r#"printf '[{"agent":"codex","period":"g","totalCost":1},{"agent":"codex","period":"f","totalCost":2},{"agent":"codex","period":"e","totalCost":3},{"agent":"codex","period":"d","totalCost":4},{"agent":"codex","period":"c","totalCost":5},{"agent":"codex","period":"b","totalCost":6},{"agent":"codex","period":"a","totalCost":7,"modelBreakdowns":[{"modelName":"first","cost":4},{"modelName":"last","cost":3}]}]'"#;
    let mut watch = Watch::table(report, &[]);
    watch.until_count("(untitled)", 7);
    termios::tcsetwinsize(
        &watch.slave,
        termios::Winsize {
            ws_row: 6,
            ws_col: 120,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    watch.key(b"m");
    watch.until("$3.000");
    watch.key(b"\x1b[6~");
    let page = watch.until_count("(unattributed)", 3);
    for cost in ["$4.000", "$5.000", "$6.000"] {
        assert!(page.contains(cost), "{page}");
    }
    watch.key(b"\x1b[6~");
    let page = watch.until("last");
    assert!(page.contains("> codex") && page.contains("$7.000"));
    watch.key(b"\x1b[5~");
    watch.until_count("(unattributed)", 3);
    watch.key(b"\x1b[5~");
    watch.until_count("(unattributed)", 3);
    watch.select(b"\x1b[B", "$2.000");
    watch.select(b"\x1b[B", "$3.000");
    watch.key(b"\x1b[6~");
    let page = watch.until_count("(unattributed)", 3);
    assert!(page.contains("$4.000") && page.contains("$6.000"));
    watch.quit(b"q");
}

#[test]
fn paging_back_visits_sessions_between_two_full_pages() {
    let report = r#"printf '[{"agent":"codex","period":"d","totalCost":5,"modelBreakdowns":[{"modelName":"first","cost":3},{"modelName":"second","cost":2}]},{"agent":"codex","period":"c","totalCost":1},{"agent":"codex","period":"b","totalCost":2},{"agent":"codex","period":"a","totalCost":7,"modelBreakdowns":[{"modelName":"third","cost":4},{"modelName":"last","cost":3}]}]'"#;
    let mut watch = Watch::table(report, &[]);
    watch.until_count("(untitled)", 4);
    termios::tcsetwinsize(
        &watch.slave,
        termios::Winsize {
            ws_row: 6,
            ws_col: 120,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    watch.key(b"m");
    watch.until("second");
    for key in [b"\x1b[6~", b"\x1b[5~"] {
        watch.key(key);
        let page = watch.until_count("(unattributed)", 2);
        assert!(page.contains("$1.000") && page.contains("$2.000"));
        if key == b"\x1b[6~" {
            watch.key(key);
            watch.until("last");
        }
    }
    watch.key(b"\x1b[5~");
    assert!(watch.until("second").contains("> codex"));
    watch.quit(b"q");
}

#[test]
fn pages_reach_models_beyond_the_viewport() {
    let script = r#"printf '[{"agent":"codex","period":"a","totalCost":6,"modelBreakdowns":[{"modelName":"first","cost":3},{"modelName":"second","cost":2},{"modelName":"last","cost":1}]}]'"#;
    let mut watch = Watch::table(script, &[]);
    assert!(watch.until("$6.000").contains("1 of 1 all"));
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
    watch.key(b"m");
    assert!(watch.until("first").contains("1–2 of 4 top"));
    for (model, range) in [("second", "1 + 3 of 4"), ("last", "1 + 4 of 4 end")] {
        watch.key(b"\x1b[6~");
        let frame = watch.until(model);
        assert!(frame.contains("> codex") && frame.contains(range));
    }
    watch.key(b"\x1b[6~");
    assert!(watch.until("last").contains("> codex"));
    watch.key(b"\x1b[5~");
    assert!(watch.until("second").contains("> codex"));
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

#[test]
fn stacked_paging_keeps_every_session_visible_across_model_counts() {
    let report = r#"printf '[{"agent":"codex","period":"z","totalCost":1},{"agent":"codex","period":"y","totalCost":2},{"agent":"codex","period":"x","totalCost":3},{"agent":"codex","period":"w","totalCost":4,"modelBreakdowns":[{"modelName":"first","cost":2},{"modelName":"last","cost":2}]},{"agent":"codex","period":"v","totalCost":5},{"agent":"codex","period":"u","totalCost":6},{"agent":"codex","period":"t","totalCost":7},{"agent":"codex","period":"r","totalCost":9},{"agent":"codex","period":"s","totalCost":8}]'"#;
    let mut watch = Watch::start(report, &[]);
    let initial = watch.until("q Quit");
    let frame = initial.rsplit("\x1b[2J").next().unwrap();
    assert!(frame.lines().next().unwrap().contains("[1 Explorer]"));
    assert!(frame.lines().last().unwrap().contains("Enter Details"));
    assert!(frame.contains("s Sort  r Refresh  q Quit"));
    assert!(frame.lines().nth(1).unwrap().starts_with("$45.000"));
    watch.resize(80, 18);
    watch.key(b"1");
    let first = watch.until("q Quit");
    watch.key(b"\x1b[6~");
    let next = watch.until("q Quit");
    assert!(first.contains("Enter Details") && first.contains("s Sort  r Refresh  q Quit"));
    assert!(
        first
            .lines()
            .any(|line| line.contains("Main") && line.contains("Subagents"))
    );
    assert!(first.contains("1–3 of 9") && next.contains("4–6 of 9"));
    assert!(next.contains("first") && next.contains("last"));
    watch.quit(b"q");
}

#[test]
fn claude_cli_details_show_the_launcher_only_in_all_agent_watch() {
    for (agent, command) in [
        ("all", "claude -p sample"),
        ("claude", "claude -p sample"),
        ("all", "git status"),
        ("all", "rg codex src"),
        ("all", "claude --help | grep -- --print"),
        ("all", "claude --version && mkdir -p build"),
        ("all", "claude -- -p"),
        ("all", "codex exec sample"),
    ] {
        let home = TempDir::new("claude-launch");
        let script = r#"mkdir -p "$HOME/.claude/projects/repo"
echo '{"type":"assistant","timestamp":"2026-01-01T00:00:00Z","cwd":"/work/repo","message":{"content":[{"type":"tool_use","name":"Bash","id":"call","input":{"command":"claude -p sample"}}]}}
{"type":"user","timestamp":"2026-01-01T00:00:03Z","message":{"content":[{"type":"tool_result","tool_use_id":"call"}]}}' > "$HOME/.claude/projects/repo/parent.jsonl"
echo '{"type":"user","entrypoint":"cli","parentUuid":null,"cwd":"/work/repo","timestamp":"2026-01-01T00:00:02Z"}' > "$HOME/.claude/projects/repo/child.jsonl"
echo '[{"agent":"claude","sessionId":"child","totalCost":1}]'"#;
        let script = script.replace("claude -p sample", command);
        let mut watch = Watch::terminal_for((home, agent), &script, &[], "1", "0;15");
        watch.until("q Quit");
        watch.key(b"\r");
        let details = watch.until("Cache hit");
        assert_eq!(
            details.contains("Launched by  claude"),
            agent == "all" && command == "claude -p sample"
        );
        watch.quit(b"q");
    }
}
