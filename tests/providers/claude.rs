use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use agburn::metadata::{Agent, Metadata, SessionKey};
use agburn::providers::collect_claude;
use agburn::timestamps::parse_timestamp;

static NEXT_TEMP_ID: AtomicUsize = AtomicUsize::new(0);

struct TempHome {
    path: PathBuf,
}

impl TempHome {
    fn new(prefix: &str) -> Self {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("agburn_test_{prefix}_{}_{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempHome {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn claude_key(id: &str) -> SessionKey {
    SessionKey {
        agent: Agent::Claude,
        id: id.to_string(),
    }
}

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut file = File::create(path).unwrap();
    file.write_all(bytes).unwrap();
}

fn set_mtime(path: &Path, time: SystemTime) {
    let file = File::options().write(true).open(path).unwrap();
    file.set_modified(time).unwrap();
}

#[test]
fn only_executed_commands_with_known_ends_match() {
    use agburn::launch::Launches;
    let home = TempHome::new("intervals");
    let mut meta = Metadata::default();
    let mut facts = Launches::new(home.path().into(), std::env::temp_dir());
    let at = parse_timestamp("2026-01-01T00:00:02Z").unwrap();
    let folder = home.path().join("project");
    for (id, request, result) in [
        ("background", r#","run_in_background":true"#, ""),
        (
            "denied",
            "",
            r#","is_error":true,"content":"User denied permission""#,
        ),
        ("nonzero", "", r#","is_error":true,"content":"Exit code 1""#),
        ("foreground", "", ""),
    ] {
        let cwd = serde_json::to_string(&folder.join(id)).unwrap();
        let transcript = format!(
            r#"{{"type":"assistant","timestamp":"2026-01-01T00:00:00Z","cwd":{cwd},"message":{{"content":[{{"type":"tool_use","name":"Bash","id":"call","input":{{"command":"run"{request}}}}}]}}}}
{{"type":"user","timestamp":"2026-01-01T00:00:03Z","message":{{"content":[{{"type":"tool_result","tool_use_id":"call"{result}}}]}}}}"#
        );
        write_file(
            &home
                .path()
                .join(format!(".claude/projects/repo/{id}.jsonl")),
            transcript.as_bytes(),
        );
        facts.start(claude_key(&format!("child-{id}")), at, folder.join(id));
    }
    meta.launches = Some(facts);
    collect_claude(home.path(), None, &mut meta);
    let facts = meta.launches.unwrap();
    assert_eq!(
        facts.launcher(&claude_key("child-foreground")),
        Some(&claude_key("foreground"))
    );
    assert_eq!(facts.launcher(&claude_key("child-background")), None);
    assert_eq!(facts.launcher(&claude_key("child-denied")), None);
    assert_eq!(
        facts.launcher(&claude_key("child-nonzero")),
        Some(&claude_key("nonzero"))
    );
}

#[test]
fn collects_root_subagent_spans_and_title_precedence() {
    let home = TempHome::new("claude_basic");
    let proj = home.path().join(".claude/projects/my-proj");

    write_file(
        &proj.join("root-custom.jsonl"),
        concat!(
            r#"{"type":"user","message":{"content":"First user prompt"},"timestamp":"2026-11-30T09:00:00.5Z"}"#,
            "\n",
            r#"{"type":"ai-title","aiTitle":"AI generated","timestamp":"2026-11-30T09:30:00Z"}"#,
            "\n",
            r#"{"type":"custom-title","customTitle":"Custom title","timestamp":"2026-11-30T10:00:00Z"}"#,
            "\n",
        )
        .as_bytes(),
    );
    write_file(
        &proj.join("root-custom/subagents/agent-1.jsonl"),
        concat!(
            r#"{"type":"custom-title","customTitle":"Subagent ignored"}"#,
            "\n",
            r#"{"snapshot":{"timestamp":"2026-11-30T11:00:00Z"}}"#,
            "\n",
        )
        .as_bytes(),
    );
    write_file(
        &proj.join("root-ai.jsonl"),
        concat!(
            r#"{"type":"user","message":{"content":"Prompt ignored"}}"#,
            "\n",
            r#"{"type":"ai-title","title":"AI via title alias"}"#,
            "\n",
        )
        .as_bytes(),
    );
    write_file(
        &proj.join("root-prompt.jsonl"),
        concat!(
            r#"{"type":"user","message":{"content":"<command>skip</command>"}}"#,
            "\n",
            r#"{"type":"user","message":{"content":"Line one\nline two café 🚀 1234567890123456789012345678901234567890"}}"#,
            "\n",
            r#"{"type":"user","message":{"content":"Second prompt ignored"}}"#,
            "\n",
        )
        .as_bytes(),
    );
    write_file(
        &proj.join("root-untitled.jsonl"),
        b"{\"type\":\"assistant\"}\n",
    );

    let mut meta = Metadata::default();
    let warnings = collect_claude(home.path(), None, &mut meta);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

    let root = meta.get(&claude_key("root-custom")).unwrap();
    assert_eq!(root.title.as_deref(), Some("Custom title"));
    assert_eq!(root.started, parse_timestamp("2026-11-30T09:00:00.5Z"));
    assert_eq!(root.updated, parse_timestamp("2026-11-30T10:00:00Z"));
    assert_eq!(root.parent_id, None);

    let sub = meta.get(&claude_key("agent-1")).unwrap();
    assert_eq!(sub.title, None);
    assert_eq!(sub.parent_id.as_deref(), Some("root-custom"));
    assert_eq!(sub.started, parse_timestamp("2026-11-30T11:00:00Z"));
    assert_eq!(sub.updated, parse_timestamp("2026-11-30T11:00:00Z"));

    assert_eq!(
        meta.get(&claude_key("root-ai")).unwrap().title.as_deref(),
        Some("AI via title alias")
    );
    let expected_prompt: String =
        "Line one line two café 🚀 1234567890123456789012345678901234567890"
            .chars()
            .take(55)
            .collect();
    assert_eq!(
        meta.get(&claude_key("root-prompt"))
            .unwrap()
            .title
            .as_deref(),
        Some(expected_prompt.as_str())
    );
    assert_eq!(
        meta.get(&claude_key("root-untitled"))
            .unwrap()
            .title
            .as_deref(),
        Some("(untitled)")
    );
}

#[test]
fn duplicate_session_files_merge_spans_and_keep_last_discovered_title() {
    let home = TempHome::new("claude_duplicate");
    write_file(
        &home.path().join(".claude/projects/proj/shared.jsonl"),
        br#"{"type":"custom-title","title":"First","timestamp":"2026-11-30T11:00:00Z"}"#,
    );
    write_file(
        &home
            .path()
            .join(".config/claude/projects/proj/shared.jsonl"),
        br#"{"type":"custom-title","title":"Second","timestamp":"2026-11-30T10:00:00Z"}"#,
    );
    let mut meta = Metadata::default();
    assert!(collect_claude(home.path(), None, &mut meta).is_empty());
    let record = meta.get(&claude_key("shared")).unwrap();
    assert_eq!(record.title.as_deref(), Some("Second"));
    assert_eq!(record.started, parse_timestamp("2026-11-30T10:00:00Z"));
    assert_eq!(record.updated, parse_timestamp("2026-11-30T11:00:00Z"));
}

#[test]
fn collects_legacy_config_claude_root() {
    let home = TempHome::new("claude_legacy");
    let legacy = home.path().join(".config/claude/projects/legacy-proj");
    write_file(
        &legacy.join("legacy-root.jsonl"),
        concat!(
            r#"{"type":"custom-title","title":"Legacy custom","timestamp":"2026-11-30T08:00:00Z"}"#,
            "\n",
        )
        .as_bytes(),
    );

    let mut meta = Metadata::default();
    let warnings = collect_claude(home.path(), None, &mut meta);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

    let record = meta.get(&claude_key("legacy-root")).unwrap();
    assert_eq!(record.title.as_deref(), Some("Legacy custom"));
    assert_eq!(record.started, parse_timestamp("2026-11-30T08:00:00Z"));
}

#[test]
fn time_window_preserves_stale_subagent_and_stale_root_trees_while_skipping_unrelated() {
    let home = TempHome::new("claude_r01");
    let proj = home.path().join(".claude/projects/proj");

    let old_mtime = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    let recent_mtime = SystemTime::now();
    let since = parse_timestamp("2026-01-01T00:00:00Z");

    // Case 1: active root, stale subagent
    let active_root = proj.join("active-root.jsonl");
    write_file(
        &active_root,
        b"{\"type\":\"custom-title\",\"customTitle\":\"Active Root\",\"timestamp\":\"2026-11-30T11:00:00Z\"}\n",
    );
    set_mtime(&active_root, recent_mtime);

    let stale_subagent = proj.join("active-root/subagents/stale-subagent.jsonl");
    write_file(
        &stale_subagent,
        b"{\"timestamp\":\"2026-11-28T08:00:00Z\"}\n",
    );
    set_mtime(&stale_subagent, old_mtime);

    // Case 2: stale root, active subagent
    let stale_root = proj.join("stale-root.jsonl");
    write_file(
        &stale_root,
        b"{\"type\":\"ai-title\",\"aiTitle\":\"Stale Root Title\",\"timestamp\":\"2026-11-28T09:00:00Z\"}\n",
    );
    set_mtime(&stale_root, old_mtime);

    let active_subagent = proj.join("stale-root/subagents/active-subagent.jsonl");
    write_file(
        &active_subagent,
        b"{\"timestamp\":\"2026-11-30T12:00:00Z\"}\n",
    );
    set_mtime(&active_subagent, recent_mtime);

    // Case 3: unrelated stale file
    let unrelated = proj.join("unrelated-stale.jsonl");
    write_file(
        &unrelated,
        b"{\"type\":\"custom-title\",\"customTitle\":\"Should Skip\",\"timestamp\":\"2026-11-20T00:00:00Z\"}\n",
    );
    set_mtime(&unrelated, old_mtime);

    let mut meta = Metadata::default();
    let warnings = collect_claude(home.path(), since, &mut meta);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

    assert_eq!(
        meta.get(&claude_key("active-root"))
            .unwrap()
            .title
            .as_deref(),
        Some("Active Root")
    );
    let sc = meta.get(&claude_key("stale-subagent")).unwrap();
    assert_eq!(sc.parent_id.as_deref(), Some("active-root"));
    assert_eq!(sc.started, parse_timestamp("2026-11-28T08:00:00Z"));

    let sr = meta.get(&claude_key("stale-root")).unwrap();
    assert_eq!(sr.title.as_deref(), Some("Stale Root Title"));
    assert_eq!(sr.started, parse_timestamp("2026-11-28T09:00:00Z"));
    let ac = meta.get(&claude_key("active-subagent")).unwrap();
    assert_eq!(ac.parent_id.as_deref(), Some("stale-root"));
    assert_eq!(ac.updated, parse_timestamp("2026-11-30T12:00:00Z"));

    assert!(meta.get(&claude_key("unrelated-stale")).is_none());
}

#[test]
fn missing_or_unreadable_files_warn_without_aborting_other_sessions() {
    let home = TempHome::new("claude_r05");
    let proj = home.path().join(".claude/projects/proj");

    write_file(
        &proj.join("good.jsonl"),
        b"{\"type\":\"custom-title\",\"customTitle\":\"Good Session\"}\n",
    );

    #[cfg(unix)]
    {
        let broken = proj.join("broken.jsonl");
        std::os::unix::fs::symlink(proj.join("does-not-exist.jsonl"), &broken).unwrap();
    }

    let mut meta = Metadata::default();
    let warnings = collect_claude(home.path(), None, &mut meta);

    assert_eq!(
        meta.get(&claude_key("good")).unwrap().title.as_deref(),
        Some("Good Session")
    );
    #[cfg(unix)]
    {
        assert_eq!(warnings.len(), 1, "expected warning for broken symlink");
        assert!(
            warnings[0].contains("broken.jsonl"),
            "warning should mention path: {}",
            warnings[0]
        );
    }
    #[cfg(not(unix))]
    let _ = &warnings;
}

#[test]
fn skips_malformed_json_non_objects_invalid_utf8_and_non_string_fields() {
    let home = TempHome::new("claude_r06");
    let proj = home.path().join(".claude/projects/proj");

    let mut content = Vec::new();
    content.extend_from_slice(b"not json at all\n");
    content.extend_from_slice(b"[1, 2, 3]\n");
    content.extend_from_slice(b"\"just a string\"\n");
    content.extend_from_slice(b"{\"timestamp\":[1],\"snapshot\":{\"timestamp\":123}}\n");
    content
        .extend_from_slice(b"{\"type\":\"custom-title\",\"customTitle\":[\"bad\"],\"title\":42}\n");
    content.extend_from_slice(b"{\"type\":\"ai-title\",\"aiTitle\":{\"nested\":true}}\n");
    content.extend_from_slice(b"{\"type\":\"user\",\"message\":{\"content\":[123]}}\n");
    // Invalid UTF-8 byte in a line followed by a valid line.
    content.extend_from_slice(b"{\"type\":\"user\",\"message\":{\"content\":\"bad\xffbytes\"}}\n");
    content.extend_from_slice(
        b"{\"type\":\"custom-title\",\"customTitle\":\"Recovered\",\"timestamp\":\"2026-11-30T10:00:00Z\"}\n",
    );

    write_file(&proj.join("noisy.jsonl"), &content);

    let mut meta = Metadata::default();
    let warnings = collect_claude(home.path(), None, &mut meta);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

    let record = meta.get(&claude_key("noisy")).unwrap();
    assert_eq!(record.title.as_deref(), Some("Recovered"));
    assert_eq!(record.started, parse_timestamp("2026-11-30T10:00:00Z"));
}

#[test]
fn desktop_entrypoint_vetoes_any_copy_of_a_cli_start() {
    use agburn::launch::{Command, Launches};
    let home = TempHome::new("duplicate-entrypoint");
    let folder = home.path().join("repo");
    let cwd = serde_json::to_string(&folder).unwrap();
    let at = parse_timestamp("2026-01-01T00:00:02Z").unwrap();
    let mut facts = Launches::new(home.path().into(), std::env::temp_dir());
    facts.command(Command {
        owner: claude_key("parent"),
        started: at,
        ended: Some(at),
        folder,
        text: "claude -p sample".into(),
    });
    for (id, entries) in [
        ("first", ["cli", "claude-desktop"]),
        ("second", ["claude-desktop", "cli"]),
        ("cli", ["cli", "cli"]),
    ] {
        for (root, entry) in [".claude", ".config/claude"].into_iter().zip(entries) {
            let body = format!(
                r#"{{"type":"attachment","entrypoint":"{entry}","parentUuid":null,"timestamp":"2026-01-01T00:00:02Z","cwd":{cwd}}}"#
            );
            write_file(
                &home.path().join(format!("{root}/projects/repo/{id}.jsonl")),
                body.as_bytes(),
            );
        }
    }
    let mut meta = Metadata::default();
    meta.launches = Some(facts);
    collect_claude(home.path(), None, &mut meta);
    let facts = meta.launches.unwrap();
    assert_eq!(
        facts.launcher(&claude_key("cli")),
        Some(&claude_key("parent"))
    );
    for id in ["first", "second"] {
        assert_eq!(facts.launcher(&claude_key(id)), None);
    }
}
