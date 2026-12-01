use serde_json::Value;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_TEMP_DIR: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        let n = NEXT_TEMP_DIR.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("agburn-cli-{prefix}-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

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
    use std::os::unix::fs::PermissionsExt;
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

#[cfg(unix)]
fn run_env(args: &[&str], home: &Path, ccusage: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_agburn"))
        .args(args)
        .env("HOME", home)
        .env("AGBURN_CCUSAGE", ccusage)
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
            "--agent",
            "--pct",
            "--format",
        ] {
            assert!(stdout.contains(flag), "help missing {flag}");
        }
    }
    let out = run(&["--version"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    assert_eq!(out.stdout, b"agburn 0.1.0\n");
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

#[test]
fn unimplemented_formats_and_agents_exit_one() {
    let cases: &[(&[&str], &str)] = &[
        (&[], "format `pretty` is not yet implemented; use -f json"),
        (
            &["-f", "pretty"],
            "format `pretty` is not yet implemented; use -f json",
        ),
        (
            &["--format=csv"],
            "format `csv` is not yet implemented; use -f json",
        ),
        (
            &["--output", "jsonl"],
            "format `jsonl` is not yet implemented; use -f json",
        ),
        (
            &["-f", "json", "-a", "codex"],
            "agent `codex` is not yet implemented in Rust CLI",
        ),
        (
            &["-f", "json", "--agent=antigravity"],
            "agent `antigravity` is not yet implemented in Rust CLI",
        ),
    ];
    for (args, expected) in cases {
        let out = run(args);
        assert_eq!(out.status.code(), Some(1), "args={args:?}");
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8(out.stderr).unwrap().contains(expected));
    }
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
