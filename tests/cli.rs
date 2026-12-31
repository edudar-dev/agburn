#[cfg(unix)]
#[path = "cli/interactive.rs"]
mod interactive;
use std::ffi::OsStr;
use std::process::{Command, Output};

#[cfg(unix)]
use serde_json::Value;
#[cfg(unix)]
use std::fs;
#[cfg(unix)]
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::Stdio;
#[cfg(unix)]
use std::sync::atomic::{AtomicUsize, Ordering};

#[cfg(unix)]
static NEXT_TEMP_DIR: AtomicUsize = AtomicUsize::new(0);

#[cfg(unix)]
struct TempDir(PathBuf);

#[cfg(unix)]
impl TempDir {
    fn new(prefix: &str) -> Self {
        let n = NEXT_TEMP_DIR.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("agburn-cli-{prefix}-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

#[cfg(unix)]
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(args: &[impl AsRef<OsStr>]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_agburn"))
        .args(args)
        .output()
        .expect("the built CLI should run")
}

#[cfg(unix)]
fn write_exec(path: &Path, body: &str) {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    use std::process::Stdio;
    // Linux refuses to execute a file that any process holds open for writing. A test
    // thread that spawns while this process has the script open passes the descriptor
    // to its child until that child calls exec, so only a separate process may open it.
    let mut writer = Command::new("/bin/sh")
        .args(["-c", r#"cat > "$1""#, "sh"])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let script = format!("#!/bin/sh\n{body}\n");
    writer
        .stdin
        .take()
        .unwrap()
        .write_all(script.as_bytes())
        .unwrap();
    assert!(writer.wait().unwrap().success());
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

#[cfg(unix)]
fn agburn_command(home: &Path, ccusage: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_agburn"));
    command
        .env("HOME", home)
        .env("AGBURN_CCUSAGE", ccusage)
        // The developer's own values would point the run at their real agent data.
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("ORCA_USER_DATA_PATH")
        .env_remove("T3CODE_HOME")
        .env_remove("APPDATA");
    command
}

#[cfg(unix)]
fn run_env(args: &[&str], home: &Path, ccusage: &Path) -> Output {
    agburn_command(home, ccusage)
        .args(args)
        .output()
        .expect("the built CLI should run")
}

#[test]
fn help_and_version_exit_zero() {
    for option in ["--help", "-h"] {
        let out = run(&[option]);
        assert_eq!(out.status.code(), Some(0));
        assert!(out.stderr.is_empty());
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert!(stdout.contains("Usage: agburn"));
        for flag in [
            "--help",
            "--version",
            "--limit",
            "--today",
            "--since",
            "--now",
            "--agent",
            "--pct",
            "--format",
            "--watch",
            "--interval",
            "--by-model",
        ] {
            assert!(stdout.contains(flag), "help missing {flag}");
        }
    }
    let out = run(&["--version"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    assert_eq!(
        out.stdout,
        concat!("agburn ", env!("CARGO_PKG_VERSION"), "\n").as_bytes()
    );
}

#[test]
fn invalid_arguments_exit_two() {
    let cases: &[&[&str]] = &[
        &["--unknown"],
        &["--help", "extra"],
        &["--version", "extra"],
        &["extra"],
        &["-n", "0"],
        &["--limit=0"],
        &["--limit", "abc"],
        &["-n"],
        &["-a", "unknown"],
        &["--agent="],
        &["-a"],
        &["-f", "xml"],
        &["--output=xml"],
        &["-f"],
        &["-p"],
        &["--pct", "-a", "all"],
        &["--percent", "-a", "claude", "--agent=all"],
        &["--since"],
        &["--since=not-a-date"],
        &["--since", "2026-1-1"],
        &["--today", "--now"],
        &["--today", "--since", "2026-11-30"],
        &["--since=2026-11-30", "--now"],
        &["--today", "--today"],
        &["--watch", "-f", "json"],
        &["--interval", "0"],
        &["--interval=0"],
        &["--interval", "abc"],
        &["-i"],
    ];
    for args in cases {
        let out = run(args);
        assert_eq!(out.status.code(), Some(2), "args={args:?}");
        assert!(out.stdout.is_empty());
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert!(stderr.starts_with("agburn: "), "stderr={stderr}");
    }
}

#[cfg(unix)]
#[test]
fn non_utf8_argument_exits_two_without_panicking() {
    use std::os::unix::ffi::OsStrExt;
    let out = run(&[OsStr::from_bytes(b"\xff")]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.starts_with("agburn: "));
    assert!(!stderr.contains("panicked"));
}

#[cfg(unix)]
#[test]
fn antigravity_json_annotation_sqlite_swarm_and_share_pct() {
    let dir = TempDir::new("antigravity-e2e");
    let home = dir.0.join("home");
    let ag_root = home.join(".gemini/antigravity");
    fs::create_dir_all(ag_root.join("annotations")).unwrap();
    fs::create_dir_all(ag_root.join("conversations")).unwrap();

    fs::write(
        ag_root.join("annotations/ag-ann.pbtxt"),
        br#"title: "Annotated Task""#,
    )
    .unwrap();
    fs::write(ag_root.join("conversations/ag-ann.db"), b"").unwrap();

    let swarm_db = ag_root.join("conversations/ag-swarm.db");
    let con = rusqlite::Connection::open(&swarm_db).unwrap();
    con.execute_batch("CREATE TABLE trajectory_metadata_blob (data BLOB);")
        .unwrap();
    con.execute(
        "INSERT INTO trajectory_metadata_blob (data) VALUES (?1)",
        [b"\x07worker-9\x42\x01\x02Native swarm worker".as_slice()],
    )
    .unwrap();

    let ccusage = dir.0.join("ccusage");
    write_exec(
        &ccusage,
        r#"cat <<'JSON'
{"sessions":[
  {"agent":"antigravity","sessionId":"ag-ann","totalCost":3.0,"inputTokens":100,"cacheReadTokens":25,"outputTokens":10},
  {"agent":"antigravity","sessionId":"ag-swarm","totalCost":1.0,"inputTokens":40,"cacheReadTokens":0,"outputTokens":5},
  {"agent":"claude","sessionId":"cl-ignored","totalCost":99.0,"inputTokens":1,"outputTokens":1}
]}
JSON"#,
    );

    let out = run_env(&["-a", "antigravity", "-f", "json", "-p"], &home, &ccusage);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rows: Vec<Value> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(rows.len(), 2);
    let by_id = |id: &str| rows.iter().find(|r| r["id"] == id).unwrap();
    let ann = by_id("ag-ann");
    assert_eq!(ann["agent"], "antigravity");
    assert_eq!(ann["title"], "Annotated Task");
    assert_eq!(ann["total_cost"], 3.0);
    assert_eq!(ann["share_pct"], 75.0);
    assert!(ann["started"].is_string());
    assert!(ann["updated"].is_string());

    let swarm = by_id("ag-swarm");
    assert_eq!(swarm["agent"], "antigravity");
    assert_eq!(swarm["title"], "Swarm worker: worker-9");
    assert_eq!(swarm["total_cost"], 1.0);
    assert_eq!(swarm["share_pct"], 25.0);
    assert!(swarm["started"].is_string());
    assert!(swarm["updated"].is_string());
}

#[cfg(unix)]
#[test]
fn antigravity_json_subagent_folds_into_parent() {
    let dir = TempDir::new("antigravity-subagent");
    let home = dir.0.join("home");
    let ag_root = home.join(".gemini/antigravity");
    fs::create_dir_all(ag_root.join("annotations")).unwrap();
    fs::create_dir_all(ag_root.join("conversations")).unwrap();

    let parent_id = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
    let child_id = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb";

    fs::write(
        ag_root.join(format!("annotations/{parent_id}.pbtxt")),
        br#"title: "Parent Task""#,
    )
    .unwrap();
    fs::write(ag_root.join(format!("conversations/{parent_id}.db")), b"").unwrap();

    let mut blob = b"\x2a\x24".to_vec();
    blob.extend_from_slice(parent_id.as_bytes());
    blob.extend_from_slice(b"\x32\x24");
    blob.extend_from_slice(parent_id.as_bytes());
    let child_db = ag_root.join(format!("conversations/{child_id}.db"));
    let con = rusqlite::Connection::open(&child_db).unwrap();
    con.execute_batch("CREATE TABLE trajectory_metadata_blob (data BLOB);")
        .unwrap();
    con.execute(
        "INSERT INTO trajectory_metadata_blob (data) VALUES (?1)",
        [blob.as_slice()],
    )
    .unwrap();

    let ccusage = dir.0.join("ccusage");
    write_exec(
        &ccusage,
        &format!(
            r#"cat <<'JSON'
{{"sessions":[
  {{"agent":"antigravity","sessionId":"{parent_id}","totalCost":3.0,"inputTokens":100,"cacheReadTokens":25,"outputTokens":10}},
  {{"agent":"antigravity","sessionId":"{child_id}","totalCost":1.5,"inputTokens":40,"cacheReadTokens":10,"outputTokens":5}}
]}}
JSON"#
        ),
    );

    let out = run_env(&["-a", "antigravity", "-f", "json"], &home, &ccusage);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rows: Vec<Value> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["id"], parent_id);
    assert_eq!(rows[0]["title"], "Parent Task");
    assert_eq!(rows[0]["kids"], 1);
    assert_eq!(rows[0]["main_cost"], 3.0);
    assert_eq!(rows[0]["child_cost"], 1.5);
    assert_eq!(rows[0]["total_cost"], 4.5);
}

#[cfg(unix)]
#[test]
fn missing_home_exits_one() {
    let dir = TempDir::new("missing-home");
    let ccusage = dir.0.join("ccusage");
    write_exec(&ccusage, "printf '[]'");
    let out = Command::new(env!("CARGO_BIN_EXE_agburn"))
        .args(["-f", "json"])
        .env("HOME", "")
        .env("AGBURN_CCUSAGE", &ccusage)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8(out.stderr).unwrap().contains("HOME"));
}

#[cfg(unix)]
#[test]
fn claude_json_rollup_with_share_pct_and_r05_warning() {
    let dir = TempDir::new("claude-e2e");
    let home = dir.0.join("home");
    let proj = home.join(".claude/projects/proj");
    fs::create_dir_all(proj.join("root-1/subagents")).unwrap();
    fs::write(
        proj.join("root-1.jsonl"),
        "{\"type\":\"custom-title\",\"customTitle\":\"Root Title\",\"timestamp\":\"2026-11-30T09:00:00Z\"}\n\
         {\"type\":\"assistant\",\"timestamp\":\"2026-11-30T10:00:00Z\"}\n",
    ).unwrap();
    fs::write(
        proj.join("root-1/subagents/agent-sub1.jsonl"),
        "{\"type\":\"user\",\"message\":{\"content\":\"Sub\"},\"timestamp\":\"2026-11-30T10:30:00Z\"}\n",
    ).unwrap();
    fs::write(
        proj.join("root-2.jsonl"),
        "{\"type\":\"custom-title\",\"customTitle\":\"Second\",\"timestamp\":\"2026-11-30T08:00:00Z\"}\n",
    ).unwrap();
    std::os::unix::fs::symlink(proj.join("missing.jsonl"), proj.join("broken.jsonl")).unwrap();

    let ccusage = dir.0.join("ccusage");
    write_exec(
        &ccusage,
        r#"cat <<'JSON'
{"sessions":[
  {"agent":"claude","sessionId":"root-1","totalCost":3.0,"inputTokens":100,"cacheReadTokens":50,"outputTokens":20},
  {"agent":"claude","sessionId":"agent-sub1","totalCost":1.0,"inputTokens":40,"cacheReadTokens":10,"outputTokens":5},
  {"agent":"claude","sessionId":"root-2","totalCost":4.0,"inputTokens":60,"cacheReadTokens":0,"outputTokens":10},
  {"agent":"codex","sessionId":"codex-1","totalCost":99.0,"inputTokens":1,"outputTokens":1}
]}
JSON"#,
    );

    let out = run_env(&["-a", "claude", "-f", "json", "-p"], &home, &ccusage);
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("broken.jsonl"), "stderr={stderr}");

    let rows: Vec<Value> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["id"], "root-1");
    assert_eq!(rows[0]["title"], "Root Title");
    assert_eq!(rows[0]["kids"], 1);
    assert_eq!(rows[0]["main_cost"], 3.0);
    assert_eq!(rows[0]["child_cost"], 1.0);
    assert_eq!(rows[0]["total_cost"], 4.0);
    assert_eq!(rows[0]["input_tokens"], 140);
    assert_eq!(rows[0]["cache_tokens"], 60);
    assert_eq!(rows[0]["output_tokens"], 25);
    assert_eq!(rows[0]["duration_seconds"], 5400);
    assert_eq!(rows[0]["share_pct"], 50.0);
    assert_eq!(rows[0]["share_pct_fmt"], "50.0%");
    assert_eq!(rows[1]["id"], "root-2");
    assert_eq!(rows[1]["share_pct"], 50.0);
}

#[cfg(unix)]
#[test]
fn pricing_errors_exit_one_with_diagnostic() {
    let dir = TempDir::new("pricing-err");
    let home = dir.0.join("home");
    fs::create_dir_all(&home).unwrap();
    for (body, expected) in [
        ("printf 'not-json'", "invalid pricing JSON"),
        (
            r#"printf '[{"agent":"claude","sessionId":"s1","totalCost":"NaN"}]'"#,
            "totalCost must be a finite number or numeric string",
        ),
    ] {
        let ccusage = dir.0.join("ccusage");
        write_exec(&ccusage, body);
        let out = run_env(&["-f", "json"], &home, &ccusage);
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8(out.stderr).unwrap().contains(expected));
    }
}

#[cfg(unix)]
#[test]
fn codex_json_nested_rollup_index_title_unified_tokens_and_share_pct() {
    let dir = TempDir::new("codex-e2e");
    let home = dir.0.join("home");
    let codex_dir = home.join(".codex");
    let sessions_dir = codex_dir.join("sessions/2026/11/30");
    fs::create_dir_all(&sessions_dir).unwrap();
    fs::write(
        codex_dir.join("session_index.jsonl"),
        "{\"id\":\"cx-root\",\"thread_name\":\"Codex Index Title\"}\n\
         {\"id\":\"cx-two\",\"thread_name\":\"Second Codex\"}\n",
    )
    .unwrap();
    fs::write(
        sessions_dir.join("rollout-root.jsonl"),
        "{\"timestamp\":\"2026-11-30T09:00:00Z\",\"type\":\"session_meta\",\"payload\":{\"id\":\"cx-root\",\"timestamp\":\"2026-11-30T09:00:00Z\"}}\n\
         {\"timestamp\":\"2026-11-30T10:00:00Z\",\"type\":\"event_msg\"}\n",
    )
    .unwrap();
    fs::write(
        sessions_dir.join("rollout-child.jsonl"),
        "{\"timestamp\":\"2026-11-30T09:15:00Z\",\"type\":\"session_meta\",\"payload\":{\"id\":\"cx-child\",\"timestamp\":\"2026-11-30T09:15:00Z\",\"source\":{\"subagent\":{\"thread_spawn\":{\"parent_thread_id\":\"cx-root\"}}}}}\n\
         {\"timestamp\":\"2026-11-30T10:30:00Z\",\"type\":\"event_msg\"}\n",
    )
    .unwrap();
    fs::write(
        sessions_dir.join("rollout-two.jsonl"),
        "{\"timestamp\":\"2026-11-30T08:00:00Z\",\"type\":\"session_meta\",\"payload\":{\"id\":\"cx-two\",\"timestamp\":\"2026-11-30T08:00:00Z\"}}\n",
    )
    .unwrap();

    let ccusage = dir.0.join("ccusage");
    write_exec(
        &ccusage,
        r#"cat <<'JSON'
{"sessions":[
  {"agent":"codex","sessionId":"cx-root","totalCost":3.0,"inputTokens":100,"cacheReadTokens":40,"outputTokens":10},
  {"agent":"codex","sessionId":"cx-child","totalCost":1.0,"inputTokens":20,"cacheReadTokens":80,"outputTokens":5},
  {"agent":"codex","sessionId":"cx-two","totalCost":4.0,"inputTokens":50,"cacheReadTokens":0,"outputTokens":10},
  {"agent":"claude","sessionId":"cl-ignored","totalCost":99.0,"inputTokens":1,"outputTokens":1}
]}
JSON"#,
    );

    let out = run_env(&["-a", "codex", "-f", "json", "-p"], &home, &ccusage);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rows: Vec<Value> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["agent"], "codex");
    assert_eq!(rows[0]["id"], "cx-root");
    assert_eq!(rows[0]["title"], "Codex Index Title");
    assert_eq!(rows[0]["kids"], 1);
    assert_eq!(rows[0]["main_cost"], 3.0);
    assert_eq!(rows[0]["child_cost"], 1.0);
    assert_eq!(rows[0]["total_cost"], 4.0);
    assert_eq!(rows[0]["input_tokens"], 120);
    assert_eq!(rows[0]["cache_tokens"], 120);
    assert_eq!(rows[0]["output_tokens"], 15);
    assert_eq!(rows[0]["duration_seconds"], 5400);
    assert_eq!(rows[0]["share_pct"], 50.0);
    assert_eq!(rows[0]["share_pct_fmt"], "50.0%");
    assert_eq!(rows[1]["agent"], "codex");
    assert_eq!(rows[1]["id"], "cx-two");
    assert_eq!(rows[1]["title"], "Second Codex");
    assert_eq!(rows[1]["share_pct"], 50.0);
}

#[cfg(unix)]
#[test]
fn all_agents_json_isolates_identical_ids_and_reports_warnings() {
    let dir = TempDir::new("all-agents-r02");
    let home = dir.0.join("home");
    let claude_proj = home.join(".claude/projects/proj");
    fs::create_dir_all(claude_proj.join("shared-id/subagents")).unwrap();
    fs::write(
        claude_proj.join("shared-id.jsonl"),
        "{\"type\":\"custom-title\",\"customTitle\":\"Claude Root\",\"timestamp\":\"2026-11-30T10:00:00Z\"}\n",
    )
    .unwrap();
    fs::write(
        claude_proj.join("shared-id/subagents/shared-child.jsonl"),
        "{\"type\":\"user\",\"message\":{\"content\":\"Sub\"},\"timestamp\":\"2026-11-30T10:30:00Z\"}\n",
    )
    .unwrap();
    std::os::unix::fs::symlink(
        claude_proj.join("missing.jsonl"),
        claude_proj.join("claude-broken.jsonl"),
    )
    .unwrap();

    let codex_dir = home.join(".codex");
    let codex_sessions = codex_dir.join("sessions");
    fs::create_dir_all(&codex_sessions).unwrap();
    fs::write(
        codex_dir.join("session_index.jsonl"),
        "{\"id\":\"shared-id\",\"thread_name\":\"Codex Root\"}\n",
    )
    .unwrap();
    fs::write(
        codex_sessions.join("rollout-root.jsonl"),
        "{\"timestamp\":\"2026-11-30T09:00:00Z\",\"type\":\"session_meta\",\"payload\":{\"id\":\"shared-id\",\"timestamp\":\"2026-11-30T09:00:00Z\"}}\n\
         {\"timestamp\":\"2026-11-30T09:30:00Z\",\"type\":\"event_msg\"}\n",
    )
    .unwrap();
    fs::write(
        codex_sessions.join("rollout-child.jsonl"),
        "{\"timestamp\":\"2026-11-30T09:10:00Z\",\"type\":\"session_meta\",\"payload\":{\"id\":\"shared-child\",\"timestamp\":\"2026-11-30T09:10:00Z\",\"source\":{\"subagent\":{\"thread_spawn\":{\"parent_thread_id\":\"shared-id\"}}}}}\n\
         {\"timestamp\":\"2026-11-30T09:40:00Z\",\"type\":\"event_msg\"}\n",
    )
    .unwrap();
    std::os::unix::fs::symlink(
        codex_sessions.join("missing.jsonl"),
        codex_sessions.join("codex-broken.jsonl"),
    )
    .unwrap();

    let ccusage = dir.0.join("ccusage");
    write_exec(
        &ccusage,
        r#"cat <<'JSON'
{"sessions":[
  {"agent":"claude","sessionId":"shared-id","totalCost":1.0,"inputTokens":10,"outputTokens":2},
  {"agent":"claude","sessionId":"shared-child","totalCost":0.5,"inputTokens":5,"outputTokens":1},
  {"agent":"codex","sessionId":"shared-id","totalCost":2.0,"inputTokens":20,"outputTokens":4},
  {"agent":"codex","sessionId":"shared-child","totalCost":0.25,"inputTokens":6,"outputTokens":2}
]}
JSON"#,
    );

    let out = run_env(&["-a", "all", "-f", "json"], &home, &ccusage);
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("claude-broken.jsonl"), "stderr={stderr}");
    assert!(stderr.contains("codex-broken.jsonl"), "stderr={stderr}");

    let rows: Vec<Value> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["agent"], "claude");
    assert_eq!(rows[0]["id"], "shared-id");
    assert_eq!(rows[0]["title"], "Claude Root");
    assert_eq!(rows[0]["kids"], 1);
    assert_eq!(rows[0]["main_cost"], 1.0);
    assert_eq!(rows[0]["child_cost"], 0.5);
    assert_eq!(rows[0]["total_cost"], 1.5);
    assert_eq!(rows[0]["input_tokens"], 15);
    assert_eq!(rows[0]["output_tokens"], 3);
    assert_eq!(rows[0]["duration_seconds"], 1800);

    assert_eq!(rows[1]["agent"], "codex");
    assert_eq!(rows[1]["id"], "shared-id");
    assert_eq!(rows[1]["title"], "Codex Root");
    assert_eq!(rows[1]["kids"], 1);
    assert_eq!(rows[1]["main_cost"], 2.0);
    assert_eq!(rows[1]["child_cost"], 0.25);
    assert_eq!(rows[1]["total_cost"], 2.25);
    assert_eq!(rows[1]["input_tokens"], 26);
    assert_eq!(rows[1]["output_tokens"], 6);
    assert_eq!(rows[1]["duration_seconds"], 2400);
}

#[cfg(unix)]
#[test]
fn pretty_csv_and_jsonl_formats_and_r14_title_sanitization() {
    let dir = TempDir::new("formats-r14");
    let home = dir.0.join("home");
    let proj = home.join(".claude/projects/proj");
    fs::create_dir_all(&proj).unwrap();
    fs::write(
        proj.join("s1.jsonl"),
        "{\"type\":\"custom-title\",\"customTitle\":\"\\u001b[31mLine1\\u001b[0m\\nLine2\",\"timestamp\":\"2026-11-30T09:00:00Z\"}\n\
         {\"type\":\"assistant\",\"timestamp\":\"2026-11-30T10:00:00Z\"}\n",
    )
    .unwrap();

    let ccusage = dir.0.join("ccusage");
    write_exec(
        &ccusage,
        r#"printf '[{"agent":"claude","sessionId":"s1","totalCost":2.5,"inputTokens":1000,"cacheReadTokens":500,"outputTokens":250}]'"#,
    );

    let pretty = run_env(&["-a", "claude", "-p"], &home, &ccusage);
    assert_eq!(
        pretty.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&pretty.stderr)
    );
    let pretty_stdout = String::from_utf8(pretty.stdout).unwrap();
    assert!(
        pretty_stdout.contains("AGENT       | ID"),
        "stdout={pretty_stdout}"
    );
    assert!(pretty_stdout.contains("SHARE"), "stdout={pretty_stdout}");
    assert!(pretty_stdout.contains("100.0%"), "stdout={pretty_stdout}");
    assert!(
        pretty_stdout.contains("Line1 Line2"),
        "stdout={pretty_stdout}"
    );
    assert!(!pretty_stdout.contains('\x1b'), "stdout={pretty_stdout}");

    let csv = run_env(&["-a", "claude", "-f", "csv", "-p"], &home, &ccusage);
    assert_eq!(csv.status.code(), Some(0));
    let csv_stdout = String::from_utf8(csv.stdout).unwrap();
    assert!(csv_stdout.starts_with(
        "agent,id,started,updated,duration_seconds,total_cost,main_cost,child_cost,share_pct,kids,input_tokens,cache_tokens,output_tokens,cache_pct,title\n"
    ));
    assert!(
        csv_stdout.contains("\"\x1b[31mLine1\x1b[0m\nLine2\""),
        "csv_stdout={csv_stdout}"
    );

    let jsonl = run_env(&["-a", "claude", "--output", "jsonl"], &home, &ccusage);
    assert_eq!(jsonl.status.code(), Some(0));
    let jsonl_stdout = String::from_utf8(jsonl.stdout).unwrap();
    let lines: Vec<&str> = jsonl_stdout.lines().collect();
    assert_eq!(lines.len(), 1);
    let row: Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(row["id"], "s1");
    assert_eq!(row["title"], "\x1b[31mLine1\x1b[0m\nLine2");
}

#[cfg(unix)]
#[test]
fn closed_stdout_pipe_exits_zero_without_stderr() {
    let dir = TempDir::new("broken-pipe");
    let home = dir.0.join("home");
    fs::create_dir_all(&home).unwrap();
    let ccusage = dir.0.join("ccusage");
    write_exec(
        &ccusage,
        r#"awk 'BEGIN{printf "["; for(i=1;i<=2000;i++){if(i>1)printf ","; printf "{\"agent\":\"claude\",\"sessionId\":\"s%d\",\"totalCost\":1.0,\"inputTokens\":10,\"outputTokens\":5}", i} print "]"}'"#,
    );

    let mut child = agburn_command(&home, &ccusage)
        .args(["-n", "2000"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the built CLI should spawn");
    drop(child.stdout.take().unwrap());
    let out = child.wait_with_output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.stderr.is_empty(),
        "expected empty stderr, got: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[cfg(unix)]
#[test]
fn since_window_filters_and_defaults_to_unlimited_with_local_display_offset() {
    let dir = TempDir::new("since-unlimited");
    let home = dir.0.join("home");
    let proj = home.join(".claude/projects/proj");
    fs::create_dir_all(&proj).unwrap();

    let mut sessions = Vec::new();
    for minute in 0..16 {
        let id = format!("s-{minute:02}");
        fs::write(
            proj.join(format!("{id}.jsonl")),
            format!(
                "{{\"type\":\"custom-title\",\"customTitle\":\"Session {minute}\",\"timestamp\":\"2026-11-30T10:{minute:02}:00Z\"}}\n"
            ),
        )
        .unwrap();
        sessions.push(format!(
            "{{\"agent\":\"claude\",\"sessionId\":\"{id}\",\"totalCost\":1.0,\"inputTokens\":10,\"outputTokens\":5}}"
        ));
    }
    fs::write(
        proj.join("s-old.jsonl"),
        "{\"type\":\"custom-title\",\"customTitle\":\"Old\",\"timestamp\":\"2026-11-29T23:59:59Z\"}\n",
    )
    .unwrap();
    sessions.push(
        "{\"agent\":\"claude\",\"sessionId\":\"s-old\",\"totalCost\":1.0,\"inputTokens\":10,\"outputTokens\":5}".into(),
    );

    let ccusage = dir.0.join("ccusage");
    write_exec(
        &ccusage,
        &format!("cat <<'JSON'\n[{}]\nJSON", sessions.join(",")),
    );

    let run_utc = |args: &[&str]| {
        agburn_command(&home, &ccusage)
            .args(args)
            .env("TZ", "UTC")
            .output()
            .unwrap()
    };

    let windowed = run_utc(&["--since", "2026-11-30", "-a", "claude", "-f", "json"]);
    assert_eq!(windowed.status.code(), Some(0));
    let rows: Vec<Value> = serde_json::from_slice(&windowed.stdout).unwrap();
    assert_eq!(rows.len(), 16);
    assert!(rows.iter().all(|r| r["id"] != "s-old"));
    assert_eq!(rows[0]["started"], "2026-11-30T10:15:00+00:00");

    let default_limited = run_utc(&["-a", "claude", "-f", "json"]);
    assert_eq!(default_limited.status.code(), Some(0));
    let default_rows: Vec<Value> = serde_json::from_slice(&default_limited.stdout).unwrap();
    assert_eq!(default_rows.len(), 15);

    let now_window = run_utc(&["--now", "-a", "claude", "-f", "json"]);
    assert_eq!(now_window.status.code(), Some(0));
    let now_rows: Vec<Value> = serde_json::from_slice(&now_window.stdout).unwrap();
    assert!(now_rows.is_empty());
}

#[cfg(unix)]
#[test]
fn agent_filter_passes_subcommand_to_ccusage_and_isolates_rows() {
    let dir = TempDir::new("agent-subcommand");
    let home = dir.0.join("home");
    fs::create_dir_all(&home).unwrap();
    let argv_log = dir.0.join("argv.txt");

    let ccusage = dir.0.join("ccusage");
    write_exec(
        &ccusage,
        &format!(
            r#"printf '%s\n' "$@" > "{}"
cat <<'JSON'
{{"sessions":[
  {{"sessionId":"cx-1","costUSD":2.0,"inputTokens":20,"cacheReadTokens":15,"outputTokens":5}},
  {{"agent":"claude","sessionId":"cl-1","totalCost":9.0,"inputTokens":90,"outputTokens":10}}
]}}
JSON"#,
            argv_log.display()
        ),
    );

    let out = run_env(&["-a", "codex", "-f", "json"], &home, &ccusage);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let recorded_args = fs::read_to_string(&argv_log).unwrap();
    let args: Vec<&str> = recorded_args.lines().collect();
    assert_eq!(args, ["codex", "session", "--json"]);

    let rows: Vec<Value> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["agent"], "codex");
    assert_eq!(rows[0]["id"], "cx-1");
    assert_eq!(rows[0]["total_cost"], 2.0);
    assert_eq!(rows[0]["input_tokens"], 20);
    assert_eq!(rows[0]["cache_tokens"], 15);
    assert_eq!(rows[0]["output_tokens"], 5);
}

#[cfg(unix)]
#[test]
fn codex_by_model_reads_the_unified_report_for_per_model_cost() {
    let dir = TempDir::new("by-model");
    let ccusage = dir.0.join("ccusage");
    write_exec(
        &ccusage,
        r#"[ "$1" = session ] || exit 9
printf '[{"agent":"codex","period":"kept","totalCost":2,"modelBreakdowns":[{"modelName":"model-a","cost":2}]},{"agent":"claude","period":"other","totalCost":1}]'"#,
    );
    let out = run_env(&["-a", "codex", "--by-model"], &dir.0, &ccusage);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        stdout.contains("model-a") && stdout.contains("$2.000"),
        "{stdout}"
    );
    assert!(!stdout.contains("other"), "{stdout}");
}

#[cfg(unix)]
#[test]
fn by_model_applies_to_machine_formats() {
    let dir = TempDir::new("by-model-formats");
    let ccusage = dir.0.join("ccusage");
    write_exec(
        &ccusage,
        r#"printf '[{"period":"one","totalCost":2,"modelBreakdowns":[{"modelName":"model-a","cost":2}]}]'"#,
    );
    for format in ["csv", "json", "jsonl"] {
        let out = run_env(&["--by-model", "-f", format], &dir.0, &ccusage);
        assert_eq!(out.status.code(), Some(0), "{format}: {out:?}");
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert!(stdout.contains("model-a"), "{format}: {stdout}");
    }
}

#[cfg(unix)]
#[test]
fn antigravity_reads_the_orca_folder_named_by_the_environment() {
    let dir = TempDir::new("antigravity-orca-env");
    let annotations = dir.0.join("orca/agy-sessions/slot/annotations");
    fs::create_dir_all(&annotations).unwrap();
    fs::write(annotations.join("ag-orca.pbtxt"), br#"title: "Orca Task""#).unwrap();
    let ccusage = dir.0.join("ccusage");
    write_exec(
        &ccusage,
        r#"cat <<'JSON'
{"sessions":[{"agent":"antigravity","sessionId":"ag-orca","totalCost":1.0}]}
JSON"#,
    );

    let out = agburn_command(&dir.0.join("home"), &ccusage)
        .args(["-a", "antigravity", "-f", "json"])
        .env("ORCA_USER_DATA_PATH", dir.0.join("orca"))
        .output()
        .expect("the built CLI should run");

    let rows: Vec<Value> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(rows[0]["title"], "Orca Task");
}

#[cfg(unix)]
#[test]
fn machine_reports_link_only_cli_starts_in_all_agent_mode() {
    let dir = TempDir::new("launch");
    let project = dir.0.join(".claude/projects/repo");
    fs::create_dir_all(&project).unwrap();
    let cwd = serde_json::to_string(&project).unwrap();
    fs::write(project.join("caller.jsonl"), format!(r#"{{"type":"custom-title","customTitle":"Build"}}
{{"type":"assistant","timestamp":"2026-01-01T00:00:00Z","cwd":{cwd},"message":{{"content":[{{"type":"tool_use","name":"Bash","id":"call","input":{{"command":"claude -p test"}}}}]}}}}
{{"type":"user","timestamp":"2026-01-01T00:00:03Z","message":{{"content":[{{"type":"tool_result","tool_use_id":"call"}}]}}}}"#)).unwrap();
    for (id, entry) in [
        ("child", "cli"),
        ("desktop", "claude-desktop"),
        ("unknown", "other"),
    ] {
        fs::write(project.join(format!("{id}.jsonl")), format!(r#"{{"type":"attachment","parentUuid":null,"entrypoint":"{entry}","timestamp":"2026-01-01T00:00:01Z","cwd":{cwd}}}"#)).unwrap();
    }
    let ccusage = dir.0.join("ccusage");
    write_exec(
        &ccusage,
        r#"cat <<'JSON'
{"sessions":[
{"agent":"claude","sessionId":"caller","totalCost":1},
{"agent":"claude","sessionId":"child","totalCost":2},
{"agent":"claude","sessionId":"desktop","totalCost":3},
{"agent":"claude","sessionId":"unknown","totalCost":4}]}
JSON"#,
    );
    for format in ["json", "jsonl"] {
        let out = run_env(&["-f", format, "--by-model"], &dir.0, &ccusage);
        assert!(out.status.success());
        let rows: Vec<Value> = if format == "json" {
            serde_json::from_slice(&out.stdout).unwrap()
        } else {
            serde_json::Deserializer::from_slice(&out.stdout)
                .into_iter()
                .map(Result::unwrap)
                .collect()
        };
        assert_eq!(rows.len(), 4);
        for row in rows {
            if row["id"] == "child" {
                assert_eq!(
                    row["launched_by"],
                    serde_json::json!({"agent":"claude","title":"Build"})
                );
                assert_eq!(row["total_cost"], 2.0);
            } else {
                assert!(row.get("launched_by").is_none());
            }
        }
    }
    let out = run_env(&["-f", "json", "-a", "claude"], &dir.0, &ccusage);
    assert!(out.status.success());
    assert!(
        !String::from_utf8(out.stdout)
            .unwrap()
            .contains("launched_by")
    );
}
