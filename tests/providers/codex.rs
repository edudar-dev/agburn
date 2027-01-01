use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use agburn::metadata::{Agent, Metadata, SessionKey};
use agburn::providers::collect_codex;
use agburn::timestamps::parse_timestamp;

static NEXT_TEMP_ID: AtomicUsize = AtomicUsize::new(0);

struct TempHome(PathBuf);

impl TempHome {
    fn new(prefix: &str) -> Self {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("agburn_codex_{prefix}_{}_{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempHome {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn codex_key(id: &str) -> SessionKey {
    SessionKey {
        agent: Agent::Codex,
        id: id.to_string(),
    }
}

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    File::create(path).unwrap().write_all(bytes).unwrap();
}

fn set_mtime(path: &Path, time: SystemTime) {
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(time)
        .unwrap();
}

#[test]
fn index_titles_validate_ids_types_and_empty_overwrites() {
    let home = TempHome::new("index");
    write_file(
        &home.path().join(".codex/session_index.jsonl"),
        concat!(
            "{invalid json\n[1, 2]\n",
            "{\"id\":\"s1\",\"thread_name\":\"Earlier\"}\n",
            "{\"id\":\"s1\",\"thread_name\":\"\"}\n",
            "{\"id\":\"s2\",\"thread_name\":\"Valid title\"}\n",
            "{\"id\":\"s2\",\"thread_name\":[\"bad\"]}\n",
            "{\"id\":\"s2\",\"thread_name\":42}\n",
            "{\"id\":\"s2\",\"thread_name\":null}\n",
            "{\"id\":\"\",\"thread_name\":\"Blank\"}\n",
            "{\"id\":\"   \",\"thread_name\":\"Spaces\"}\n",
            "{\"id\":[1],\"thread_name\":\"Array id\"}\n",
            "{\"id\":123,\"thread_name\":\"Num id\"}\n",
        )
        .as_bytes(),
    );
    let mut meta = Metadata::default();
    let warnings = collect_codex(home.path(), None, &mut meta);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(
        meta.get(&codex_key("s1")).unwrap().title.as_deref(),
        Some("")
    );
    assert_eq!(
        meta.get(&codex_key("s2")).unwrap().title.as_deref(),
        Some("Valid title")
    );
    assert!(meta.get(&codex_key("")).is_none());
    assert!(meta.get(&codex_key("   ")).is_none());
}

#[test]
fn unreadable_index_and_session_emit_r05_warnings_without_aborting() {
    let home = TempHome::new("r05");
    write_file(
        &home.path().join(".codex/sessions/2026/11/30/good.jsonl"),
        b"{\"timestamp\":\"2026-11-30T09:00:00Z\",\"payload\":{\"id\":\"good\",\"timestamp\":\"2026-11-30T09:00:00Z\"}}\n",
    );
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(
            home.path().join(".codex/missing_idx.jsonl"),
            home.path().join(".codex/session_index.jsonl"),
        )
        .unwrap();
        std::os::unix::fs::symlink(
            home.path().join(".codex/missing_sess.jsonl"),
            home.path().join(".codex/sessions/2026/11/30/bad.jsonl"),
        )
        .unwrap();
    }
    let mut meta = Metadata::default();
    let warnings = collect_codex(home.path(), None, &mut meta);
    assert!(meta.get(&codex_key("good")).is_some());
    #[cfg(not(unix))]
    let _ = &warnings;
    #[cfg(unix)]
    {
        assert_eq!(warnings.len(), 2, "expected 2 warnings: {warnings:?}");
        assert!(warnings.iter().any(|w| w.contains("session_index.jsonl")));
        assert!(warnings.iter().any(|w| w.contains("bad.jsonl")));
    }
}

#[test]
fn parent_precedence_and_malformed_nested_containers() {
    let home = TempHome::new("r04");
    let dir = home.path().join(".codex/sessions/2026/11/30");
    let cases = [
        (
            "p1.jsonl",
            "{\"payload\":{\"id\":\"p1\",\"parent_thread_id\":\"top-thread\",\"parent_session_id\":\"top-sess\",\"source\":{\"subagent\":{\"thread_spawn\":{\"parent_thread_id\":\"nested\"}}}}}\n",
        ),
        (
            "p2.jsonl",
            "{\"payload\":{\"id\":\"p2\",\"parent_thread_id\":\"  \",\"parent_session_id\":\"top-sess\",\"source\":{\"subagent\":{\"thread_spawn\":{\"parent_thread_id\":\"nested\"}}}}}\n",
        ),
        (
            "p3.jsonl",
            "{\"payload\":{\"id\":\"p3\",\"source\":{\"subagent\":{\"thread_spawn\":{\"parent_thread_id\":\"nested\"}}}}}\n",
        ),
        (
            "p4.jsonl",
            "{\"payload\":{\"id\":\"p4\",\"source\":{\"subagent\":[\"bad\"]}}}\n",
        ),
        (
            "p5.jsonl",
            "{\"payload\":{\"id\":\"p5\",\"source\":\"bad\"}}\n",
        ),
    ];
    for (name, line) in cases {
        write_file(&dir.join(name), line.as_bytes());
    }
    let mut meta = Metadata::default();
    let warnings = collect_codex(home.path(), None, &mut meta);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(
        meta.get(&codex_key("p1")).unwrap().parent_id.as_deref(),
        Some("top-thread")
    );
    assert_eq!(
        meta.get(&codex_key("p2")).unwrap().parent_id.as_deref(),
        Some("top-sess")
    );
    assert_eq!(
        meta.get(&codex_key("p3")).unwrap().parent_id.as_deref(),
        Some("nested")
    );
    assert_eq!(meta.get(&codex_key("p4")).unwrap().parent_id, None);
    assert_eq!(meta.get(&codex_key("p5")).unwrap().parent_id, None);
}

#[test]
fn stale_topology_preserves_related_trees_and_skips_unrelated_spans() {
    let home = TempHome::new("r01");
    write_file(
        &home.path().join(".codex/session_index.jsonl"),
        b"{\"id\":\"old-root\",\"thread_name\":\"Old Root\"}\n",
    );
    let dir = home.path().join(".codex/sessions/2026/11/30");
    let (old_root, active_subagent, active_root, old_subagent, unrelated) = (
        dir.join("old_root.jsonl"),
        dir.join("active_subagent.jsonl"),
        dir.join("active_root.jsonl"),
        dir.join("old_subagent.jsonl"),
        dir.join("unrelated.jsonl"),
    );
    write_file(
        &old_root,
        b"{\"payload\":{\"id\":\"old-root\",\"timestamp\":\"2026-11-28T08:00:00Z\"}}\n",
    );
    write_file(&active_subagent, b"{\"payload\":{\"id\":\"active-subagent\",\"parent_thread_id\":\"old-root\",\"timestamp\":\"2026-11-30T10:00:00Z\"}}\n");
    write_file(
        &active_root,
        b"{\"payload\":{\"id\":\"active-root\",\"timestamp\":\"2026-11-30T09:00:00Z\"}}\n",
    );
    write_file(&old_subagent, b"{\"payload\":{\"id\":\"old-subagent\",\"parent_session_id\":\"active-root\",\"timestamp\":\"2026-11-28T07:00:00Z\"}}\n");
    write_file(&unrelated, b"{\"payload\":{\"id\":\"unrelated\",\"parent_thread_id\":\"other\",\"timestamp\":\"2026-11-28T06:00:00Z\"}}\n");

    let now = SystemTime::now();
    let old_time = now - Duration::from_secs(7200);
    for p in [&old_root, &old_subagent, &unrelated] {
        set_mtime(p, old_time);
    }
    for p in [&active_subagent, &active_root] {
        set_mtime(p, now);
    }

    let since = Some(chrono::DateTime::<chrono::Utc>::from(now - Duration::from_secs(3600)).into());
    let mut meta = Metadata::default();
    collect_codex(home.path(), since, &mut meta);

    let old_root_meta = meta.get(&codex_key("old-root")).unwrap();
    assert_eq!(old_root_meta.title.as_deref(), Some("Old Root"));
    assert_eq!(
        old_root_meta.started,
        parse_timestamp("2026-11-28T08:00:00Z")
    );
    let old_subagent_meta = meta.get(&codex_key("old-subagent")).unwrap();
    assert_eq!(old_subagent_meta.parent_id.as_deref(), Some("active-root"));
    assert_eq!(
        old_subagent_meta.started,
        parse_timestamp("2026-11-28T07:00:00Z")
    );
    let unrelated_meta = meta.get(&codex_key("unrelated")).unwrap();
    assert_eq!(unrelated_meta.parent_id.as_deref(), Some("other"));
    assert_eq!(unrelated_meta.started, None);
    assert_eq!(unrelated_meta.updated, None);
}

#[test]
fn malformed_headers_and_tail_payloads_fall_back_safely() {
    let home = TempHome::new("r06");
    let dir = home.path().join(".codex/sessions/2026/11/30");
    write_file(&dir.join("bad_head.jsonl"), b"{\"payload\":[1]}\n");
    write_file(
        &dir.join("mixed.jsonl"),
        concat!(
            "{\"timestamp\":\"2026-11-30T09:00:00Z\",\"payload\":{\"id\":\"mixed\"}}\n",
            "{\"payload\":{\"timestamp\":\"2026-11-30T09:30:00Z\"}}\n",
            "{\"timestamp\":\"2026-11-30T10:00:00Z\",\"payload\":[1]}\n",
            "{\"payload\":[1]}\n{\"timestamp\":[1],\"payload\":{\"timestamp\":[1]}}\nnot json\n",
        )
        .as_bytes(),
    );
    let mut meta = Metadata::default();
    let warnings = collect_codex(home.path(), None, &mut meta);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    let mixed = meta.get(&codex_key("mixed")).unwrap();
    assert_eq!(mixed.started, parse_timestamp("2026-11-30T09:00:00Z"));
    assert_eq!(mixed.updated, parse_timestamp("2026-11-30T10:00:00Z"));
}

#[test]
fn tail_handles_records_over_4096_bytes_and_truncated_final_lines() {
    let home = TempHome::new("r12");
    let dir = home.path().join(".codex/sessions/2026/11/30");
    let pad = "x".repeat(5000);
    write_file(
        &dir.join("long.jsonl"),
        format!("{{\"payload\":{{\"id\":\"long\",\"timestamp\":\"2026-11-30T09:00:00Z\"}}}}\n{{\"timestamp\":\"2026-11-30T10:15:00Z\",\"payload\":{{\"blob\":\"{pad}\"}}}}\n").as_bytes(),
    );
    write_file(
        &dir.join("trunc.jsonl"),
        format!("{{\"payload\":{{\"id\":\"trunc\",\"timestamp\":\"2026-11-30T09:00:00Z\"}}}}\n{{\"timestamp\":\"2026-11-30T09:45:00Z\"}}\n{{\"timestamp\":\"2026-11-30T11:00:00Z\",\"payload\":\"{pad}").as_bytes(),
    );
    let mut meta = Metadata::default();
    collect_codex(home.path(), None, &mut meta);
    assert_eq!(
        meta.get(&codex_key("long")).unwrap().updated,
        parse_timestamp("2026-11-30T10:15:00Z")
    );
    assert_eq!(
        meta.get(&codex_key("trunc")).unwrap().updated,
        parse_timestamp("2026-11-30T09:45:00Z")
    );
}

const COMPRESSED_FRAME_LEVEL: i32 = 0;

fn write_compressed(path: &Path, bytes: &[u8]) {
    write_file(
        path,
        &zstd::encode_all(bytes, COMPRESSED_FRAME_LEVEL).unwrap(),
    );
}

#[test]
fn compressed_rollouts_supply_parent_links_and_spans() {
    let home = TempHome::new("zst");
    write_compressed(
        &home
            .path()
            .join(".codex/sessions/2026/11/30/subagent.jsonl.zst"),
        concat!(
            "{\"payload\":{\"id\":\"subagent\",\"parent_thread_id\":\"root\",",
            "\"timestamp\":\"2026-11-30T09:00:00Z\"}}\n",
            "{\"timestamp\":\"2026-11-30T09:30:00Z\"}\n",
            "{\"timestamp\":\"2026-11-30T10:00:00Z\"}\n",
        )
        .as_bytes(),
    );
    let mut meta = Metadata::default();
    let warnings = collect_codex(home.path(), None, &mut meta);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    let subagent = meta.get(&codex_key("subagent")).unwrap();
    assert_eq!(subagent.parent_id.as_deref(), Some("root"));
    assert_eq!(subagent.started, parse_timestamp("2026-11-30T09:00:00Z"));
    assert_eq!(subagent.updated, parse_timestamp("2026-11-30T10:00:00Z"));
}

fn launch_metadata(home: &TempHome) -> Metadata {
    let mut meta = Metadata::default();
    meta.launches = Some(agburn::launch::Launches::new(
        home.path().into(),
        std::env::temp_dir(),
    ));
    meta
}

#[cfg(not(windows))]
const WORKSPACE: &str = "/work/repo";
#[cfg(windows)]
const WORKSPACE: &str = "C:/work/repo";

fn session(home: &TempHome, id: &str, source: &str) {
    let header = serde_json::json!({
        "type": "session_meta",
        "payload": {
            "id": id, "source": source, "timestamp": "2026-01-01T00:00:02Z",
            "cwd": WORKSPACE
        }
    });
    write_file(
        &home.path().join(format!(".codex/sessions/{id}.jsonl")),
        header.to_string().as_bytes(),
    );
}

#[test]
fn blank_executable_cannot_launch_a_session() {
    let home = TempHome::new("blank_executable");
    let mut meta = launch_metadata(&home);
    session(&home, "child", "exec");
    let header = serde_json::json!({"type":"session_meta","payload":{"id":"caller"}});
    let event = serde_json::json!({
        "type":"event_msg","timestamp":"2026-01-01T00:00:03Z",
        "payload":{"type":"item_completed","item":{
            "type":"CommandExecution","status":"completed",
            "command":[""],"cwd":WORKSPACE,"duration":{"secs":1,"nanos":0}
        }}
    });
    write_file(
        &home.path().join(".codex/sessions/caller.jsonl"),
        format!("{header}\n{event}\n").as_bytes(),
    );
    collect_codex(home.path(), None, &mut meta);
    assert_eq!(meta.launches.unwrap().launcher(&codex_key("child")), None);
}

#[test]
fn shell_scripts_and_literal_arguments_compete_by_folder() {
    let script = format!("codex exec -C {WORKSPACE} sample");
    assert_closest(&["pwsh", "-NoProfile", "-Command", &script]);
}

#[test]
fn script_arguments_do_not_become_shell_options() {
    assert_closest(&["bash", "deploy.sh", "-c", "prod", WORKSPACE]);
    assert_closest(&["pwsh", "-File", "deploy.ps1", "-c", "prod", WORKSPACE]);
    assert_closest(&["sh", "--", "-c", "prod", WORKSPACE]);
}

fn assert_closest(near: &[&str]) {
    let home = TempHome::new("scripts");
    let mut meta = launch_metadata(&home);
    session(&home, "child", "exec");
    let parent = Path::new(WORKSPACE).parent().unwrap();
    let script = format!("codex exec -C {WORKSPACE} sample");
    for (id, argv) in [("near", near), ("far", &["grep", "-c", &script])] {
        let header = serde_json::json!({"type":"session_meta","payload":{"id":id}});
        let event = serde_json::json!({
            "type":"event_msg","timestamp":"2026-01-01T00:00:03Z",
            "payload":{"type":"item_completed","item":{
                "type":"CommandExecution","status":"completed",
                "command":argv,"cwd":parent,"duration":{"secs":1,"nanos":0}
            }}
        });
        write_file(
            &home.path().join(format!(".codex/sessions/{id}.jsonl")),
            format!("{header}\n{event}\n").as_bytes(),
        );
    }
    collect_codex(home.path(), None, &mut meta);
    let facts = meta.launches.unwrap();
    assert_eq!(
        facts.launcher(&codex_key("child")),
        Some(&codex_key("near"))
    );
}

#[test]
fn codex_subagent_commands_link_exec_and_antigravity_to_the_root() {
    use agburn::providers::{HostDirs, collect_antigravity};
    for (directory, compressed) in [("sessions", false), ("archived_sessions", true)] {
        let home = TempHome::new("launch");
        let mut meta = launch_metadata(&home);
        let header = serde_json::json!({
            "type":"session_meta",
            "payload":{"id":"worker","parent_thread_id":"root","source":"exec",
                "timestamp":"2026-01-01T00:00:02Z","cwd":WORKSPACE}
        });
        let uri = format!("file:///{}", WORKSPACE.trim_start_matches('/'));
        let event = serde_json::json!({
            "type":"event_msg","timestamp":"2026-01-01T00:00:03Z",
            "payload":{"type":"item_completed","item":{
                "type":"CommandExecution","status":"completed",
                "command":["/bin/zsh","-lc","codex exec sample"],
                "cwd":uri,"duration":{"secs":0,"nanos":999999999}
            }}
        });
        let mut valid = event.clone();
        valid["payload"]["item"]["status"] = "failed".into();
        valid["payload"]["item"]["duration"]["secs"] = 1.into();
        let path = home.path().join(format!(".codex/{directory}/worker.jsonl"));
        let mut incomplete = valid.clone();
        incomplete["payload"]["type"] = "item_started".into();
        let mut malformed = valid.clone();
        malformed["payload"]["item"]["duration"]["nanos"] = 1_000_000_000.into();
        let mut other = header.clone();
        other["payload"]["id"] = "other".into();
        other["payload"]["parent_thread_id"] = "unrelated".into();
        write_file(
            &home.path().join(".codex/sessions/other.jsonl"),
            format!("{other}\n{event}\n{incomplete}\n{malformed}\n").as_bytes(),
        );
        let contents = format!("{header}\n{valid}\n");
        if compressed {
            write_compressed(&path.with_extension("jsonl.zst"), contents.as_bytes());
        } else {
            write_file(&path, contents.as_bytes());
        }
        session(&home, "child", "exec");
        session(&home, "desktop", "vscode");
        session(&home, "editor", "ide");
        session(&home, "interactive", "cli");
        let db_path = home.path().join(".gemini/antigravity-cli/conversations");
        fs::create_dir_all(&db_path).unwrap();
        let db = rusqlite::Connection::open(db_path.join("agy.db")).unwrap();
        db.execute_batch(
            "CREATE TABLE trajectory_meta (source INTEGER);
            INSERT INTO trajectory_meta VALUES (17);
            CREATE TABLE trajectory_metadata_blob (data BLOB);",
        )
        .unwrap();
        let mut blob = b"\x12\x06\x08\x82\xf2\xd6\xca\x06\x3a".to_vec();
        blob.push(u8::try_from(uri.len()).unwrap());
        blob.extend(uri.as_bytes());
        db.execute("INSERT INTO trajectory_metadata_blob VALUES (?1)", [blob])
            .unwrap();
        drop(db);
        collect_codex(home.path(), None, &mut meta);
        collect_antigravity(home.path(), &HostDirs::default(), None, &mut meta);
        assert_eq!(meta.root_of(&codex_key("worker")), codex_key("root"));
        let facts = meta.launches.unwrap();
        assert_eq!(
            facts.launcher(&codex_key("child")),
            Some(&codex_key("root"))
        );
        assert_eq!(
            facts.launcher(&SessionKey {
                agent: Agent::Antigravity,
                id: "agy".into()
            }),
            Some(&codex_key("root"))
        );
        for id in ["worker", "desktop", "editor", "interactive"] {
            assert_eq!(facts.launcher(&codex_key(id)), None);
        }
    }
}

#[test]
fn claude_command_links_only_codex_exec() {
    let home = TempHome::new("claude_exec");
    let mut meta = launch_metadata(&home);
    session(&home, "exec", "exec");
    session(&home, "editor", "vscode");
    let cwd = serde_json::to_string(WORKSPACE).unwrap();
    let transcript = format!(
        r#"{{"type":"assistant","timestamp":"2026-01-01T00:00:00Z","cwd":{cwd},"message":{{"content":[{{"type":"tool_use","name":"Bash","id":"call","input":{{"command":"codex exec sample"}}}}]}}}}
{{"type":"user","timestamp":"2026-01-01T00:00:03Z","message":{{"content":[{{"type":"tool_result","tool_use_id":"call"}}]}}}}"#
    );
    write_file(
        &home.path().join(".claude/projects/repo/parent.jsonl"),
        transcript.as_bytes(),
    );
    agburn::providers::collect_claude(home.path(), None, &mut meta);
    collect_codex(home.path(), None, &mut meta);
    let facts = meta.launches.unwrap();
    assert_eq!(
        facts.launcher(&codex_key("exec")),
        Some(&SessionKey {
            agent: Agent::Claude,
            id: "parent".into()
        })
    );
    assert_eq!(facts.launcher(&codex_key("editor")), None);
}

#[test]
fn corrupt_compressed_rollout_warns_and_keeps_other_sessions() {
    let home = TempHome::new("zst_corrupt");
    let dir = home.path().join(".codex/sessions/2026/11/30");
    write_file(&dir.join("bad.jsonl.zst"), b"not a zstd frame\n");
    write_file(
        &dir.join("good.jsonl"),
        b"{\"payload\":{\"id\":\"good\"}}\n",
    );
    let mut meta = Metadata::default();
    let warnings = collect_codex(home.path(), None, &mut meta);
    assert!(meta.get(&codex_key("good")).is_some());
    assert_eq!(warnings.len(), 1, "expected 1 warning: {warnings:?}");
    assert!(warnings[0].contains("bad.jsonl.zst"));
}

#[test]
fn truncated_compressed_rollout_keeps_parent_link_and_start() {
    let home = TempHome::new("zst_truncated");
    let path = home.path().join(".codex/sessions/2026/11/30/cut.jsonl.zst");
    let header = concat!(
        "{\"payload\":{\"id\":\"cut\",\"parent_thread_id\":\"root\",",
        "\"timestamp\":\"2026-11-30T09:00:00Z\"}}\n",
    );
    // Separate frames let the header survive while the second frame is cut off.
    let mut bytes = zstd::encode_all(header.as_bytes(), COMPRESSED_FRAME_LEVEL).unwrap();
    let tail = zstd::encode_all(
        &b"{\"timestamp\":\"2026-11-30T10:00:00Z\"}\n"[..],
        COMPRESSED_FRAME_LEVEL,
    )
    .unwrap();
    bytes.extend_from_slice(&tail[..tail.len() / 2]);
    write_file(&path, &bytes);
    let mut meta = Metadata::default();
    let warnings = collect_codex(home.path(), None, &mut meta);
    let cut = meta.get(&codex_key("cut")).unwrap();
    assert_eq!(cut.parent_id.as_deref(), Some("root"));
    assert_eq!(cut.updated, parse_timestamp("2026-11-30T09:00:00Z"));
    assert_eq!(warnings.len(), 1, "expected 1 warning: {warnings:?}");
}

#[test]
fn archived_rollouts_supply_parent_links_and_spans() {
    let home = TempHome::new("archived");
    write_file(
        &home.path().join(".codex/archived_sessions/subagent.jsonl"),
        concat!(
            "{\"payload\":{\"id\":\"subagent\",\"parent_thread_id\":\"root\",",
            "\"timestamp\":\"2026-11-30T09:00:00Z\"}}\n",
            "{\"timestamp\":\"2026-11-30T10:00:00Z\"}\n",
        )
        .as_bytes(),
    );
    let mut meta = Metadata::default();
    let warnings = collect_codex(home.path(), None, &mut meta);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    let subagent = meta.get(&codex_key("subagent")).unwrap();
    assert_eq!(subagent.parent_id.as_deref(), Some("root"));
    assert_eq!(subagent.started, parse_timestamp("2026-11-30T09:00:00Z"));
    assert_eq!(subagent.updated, parse_timestamp("2026-11-30T10:00:00Z"));
}

#[test]
fn codex_command_launches_a_claude_cli_session() {
    let home = TempHome::new("codex-claude");
    for command in [
        vec!["claude", "-p", "sample"],
        vec!["git", "status"],
        vec!["rg", "codex", "src"],
        vec!["codex", "exec", "sample"],
    ] {
        let mut meta = launch_metadata(&home);
        let header = serde_json::json!({"type":"session_meta","payload":{"id":"root","source":"exec","cwd":WORKSPACE,"timestamp":"2026-01-01T00:00:00Z"}});
        let event = serde_json::json!({
            "type":"event_msg","timestamp":"2026-01-01T00:00:03Z",
            "payload":{"type":"item_completed","item":{
                "type":"CommandExecution","status":"completed",
                "command":command,"cwd":WORKSPACE,"duration":{"secs":2,"nanos":0}
            }}
        });
        write_file(
            &home.path().join(".codex/sessions/root.jsonl"),
            format!("{header}\n{event}").as_bytes(),
        );
        let child = serde_json::json!({"type":"attachment","entrypoint":"cli","parentUuid":null,"timestamp":"2026-01-01T00:00:02Z","cwd":WORKSPACE});
        write_file(
            &home.path().join(".claude/projects/repo/child.jsonl"),
            child.to_string().as_bytes(),
        );
        collect_codex(home.path(), None, &mut meta);
        agburn::providers::collect_claude(home.path(), None, &mut meta);
        assert_eq!(
            meta.launches.unwrap().launcher(&SessionKey {
                agent: Agent::Claude,
                id: "child".into()
            }),
            (command[0] == "claude").then(|| codex_key("root")).as_ref()
        );
    }
}
