use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use agburn::metadata::{Agent, Metadata, SessionKey};
use agburn::providers::{HostDirs, collect_antigravity};
use agburn::timestamps::parse_timestamp;

static NEXT_TEMP_ID: AtomicUsize = AtomicUsize::new(0);

struct TempHome(PathBuf);

impl TempHome {
    fn new(prefix: &str) -> Self {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("agburn_test_{prefix}_{}_{id}", std::process::id()));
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

fn ag_key(id: &str) -> SessionKey {
    SessionKey {
        agent: Agent::Antigravity,
        id: id.to_string(),
    }
}

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    File::create(path).unwrap().write_all(bytes).unwrap();
}

#[test]
fn only_a_complete_cli_trajectory_can_be_matched() {
    use agburn::launch::{Command, Launches};
    let home = TempHome::new("launch");
    let folder = home.path().join(".gemini/antigravity-cli/conversations");
    fs::create_dir_all(&folder).unwrap();
    #[cfg(not(windows))]
    let (data, workspace) = (
        b"\x12\x06\x08\x82\xf2\xd6\xca\x06\x3a\x11file:///work/repo",
        "/work/repo",
    );
    #[cfg(windows)]
    let (data, workspace) = (
        b"\x12\x06\x08\x82\xf2\xd6\xca\x06\x3a\x14file:///C:/work/repo",
        "C:/work/repo",
    );
    for (id, source, blob) in [
        ("desktop", 1, data.as_slice()),
        ("missing", 17, &data[8..]),
        ("truncated", 17, &data[..data.len() - 1]),
        ("cli", 17, data.as_slice()),
    ] {
        let db = rusqlite::Connection::open(folder.join(format!("{id}.db"))).unwrap();
        db.execute_batch(
            "CREATE TABLE trajectory_meta (source INTEGER);
            CREATE TABLE trajectory_metadata_blob (data BLOB);",
        )
        .unwrap();
        db.execute("INSERT INTO trajectory_meta VALUES (?1)", [source])
            .unwrap();
        db.execute("INSERT INTO trajectory_metadata_blob VALUES (?1)", [blob])
            .unwrap();
    }
    let mut meta = Metadata::default();
    let mut facts = Launches::new(home.path().into(), "/tmp".into());
    let at = parse_timestamp("2026-01-01T00:00:02Z").unwrap();
    facts.command(Command {
        owner: ag_key("caller"),
        started: at,
        ended: Some(at),
        folder: workspace.into(),
        text: "run".into(),
    });
    meta.launches = Some(facts);
    collect_antigravity(home.path(), &HostDirs::default(), None, &mut meta);
    let facts = meta.launches.unwrap();
    assert_eq!(facts.launcher(&ag_key("cli")), Some(&ag_key("caller")));
    for id in ["desktop", "missing", "truncated"] {
        assert_eq!(facts.launcher(&ag_key(id)), None);
    }
}

fn write_prompts(root: &Path, id: &str, prompts: &[&str]) {
    let dir = root.join("conversations");
    fs::create_dir_all(&dir).unwrap();
    let db = rusqlite::Connection::open(dir.join(format!("{id}.db"))).unwrap();
    db.execute_batch("CREATE TABLE steps (idx INTEGER, step_type INTEGER, step_payload BLOB);")
        .unwrap();
    for (index, prompt) in prompts.iter().enumerate().rev() {
        // User input step 14, field 19, text field 2. Fixtures fit one-byte lengths.
        let size = u8::try_from(prompt.len()).unwrap();
        assert!(size < 126);
        let mut payload = vec![0x9a, 1, size + 2, 0x12, size];
        payload.extend_from_slice(prompt.as_bytes());
        db.execute(
            "INSERT INTO steps VALUES (?1, 14, ?2)",
            (i64::try_from(index).unwrap(), payload),
        )
        .unwrap();
    }
}

#[test]
fn first_prompt_supplies_a_clean_single_line_title() {
    let home = TempHome::new("prompt");
    let root = home.path().join(".gemini/antigravity-cli");
    write_prompts(
        &root,
        "cli",
        &[
            "<USER_REQUEST>  Fix\r\n   café tests </USER_REQUEST>\n<ADDITIONAL_METADATA>hidden",
            "Later question",
        ],
    );
    write_prompts(&root, "long", &[&"é".repeat(61)]);
    write_prompts(
        &root,
        "empty",
        &["<USER_REQUEST> </USER_REQUEST>", "Later question"],
    );
    let mut meta = Metadata::default();
    collect_antigravity(home.path(), &HostDirs::default(), None, &mut meta);
    let title = |id| meta.get(&ag_key(id)).unwrap().title.as_deref();
    assert_eq!(title("cli"), Some("Fix café tests"));
    assert_eq!(title("long"), Some("é".repeat(60).as_str()));
    assert_eq!(title("empty"), Some("(antigravity-cli)"));
}

#[test]
fn prompt_keeps_recorded_and_worker_titles() {
    let home = TempHome::new("recorded");
    let root = home.path().join(".gemini/antigravity-cli");
    for id in ["recorded", "worker"] {
        write_prompts(&root, id, &["Ignore this"]);
    }
    let ide = home.path().join(".gemini/antigravity");
    let id = "11111111-1111-1111-1111-111111111111";
    write_prompts(&ide, id, &["Ignore this"]);
    write_file(
        &ide.join(format!("brain/{id}/notes.md")),
        b"# Existing heading",
    );
    annotate(&root, "recorded");
    write_swarm_db(
        &root.join("conversations/worker.db"),
        "CREATE TABLE trajectory_metadata_blob (data BLOB);",
        Some(b"\x08beta-worker\x42Native swarm worker"),
    );
    let mut meta = Metadata::default();
    collect_antigravity(home.path(), &HostDirs::default(), None, &mut meta);
    let title = |id| meta.get(&ag_key(id)).unwrap().title.as_deref();
    assert_eq!(title(id), Some("Existing heading"));
    assert_eq!(title("recorded"), Some("recorded"));
    assert_eq!(title("worker"), Some("Swarm worker: beta-worker"));
}

#[test]
fn linked_cli_subagent_keeps_its_fallback_even_in_an_unknown_folder() {
    let home = TempHome::new("linked-cli");
    let root = home.path().join(".gemini/antigravity-cli-dev");
    let parent = "11111111-1111-1111-1111-111111111111";
    write_prompts(&root, "subagent", &["Ignore this"]);
    let link = format!("\x2a\x24{parent}\x32\x24{parent}");
    write_swarm_db(
        &root.join("conversations/subagent.db"),
        "CREATE TABLE trajectory_metadata_blob (data BLOB);",
        Some(link.as_bytes()),
    );
    let mut meta = Metadata::default();
    collect_antigravity(home.path(), &HostDirs::default(), None, &mut meta);
    let subagent = meta.get(&ag_key("subagent")).unwrap();
    assert_eq!(subagent.parent_id.as_deref(), Some(parent));
    assert_eq!(subagent.source, None);
    assert_eq!(subagent.title.as_deref(), Some("(antigravity-cli)"));
}

#[test]
fn session_source_comes_from_the_discovered_folder() {
    let home = TempHome::new("source");
    let cases = [
        (".gemini/antigravity", "ide", Some("Antigravity IDE")),
        (".gemini/antigravity-cli", "cli", Some("Antigravity CLI")),
        (".gemini/antigravity-acp", "acp", Some("Antigravity ACP")),
        (".gemini/antigravity-backup", "other", None),
        (".gemini/sessions/slot", "orca", Some("Orca")),
        (
            ".t3/dev/providers/antigravity/p/antigravity-acp",
            "t3",
            Some("T3 Code"),
        ),
    ];
    for (root, id, _) in cases {
        write_prompts(&home.path().join(root), id, &["Test"]);
    }
    let mut meta = Metadata::default();
    collect_antigravity(home.path(), &HostDirs::default(), None, &mut meta);
    for (_, id, expected) in cases {
        assert_eq!(meta.get(&ag_key(id)).unwrap().source, expected, "{id}");
    }
}

#[test]
fn unescapes_pbtxt_titles_including_octal_hex_unicode_and_malformed() {
    let home = TempHome::new("ag_r13");
    let ann = home.path().join(".gemini/antigravity/annotations");

    write_file(&ann.join("octal.pbtxt"), br#"title: "Caf\303\251""#);
    write_file(&ann.join("hex.pbtxt"), br#"title: "Caf\xc3\xa9""#);
    write_file(
        &ann.join("escapes.pbtxt"),
        br#"title: "a\"b\\c\nd\te\u00e9\U0001f680""#,
    );
    write_file(
        &ann.join("literal_utf8.pbtxt"),
        "title: \"Café 🚀\"".as_bytes(),
    );
    write_file(&ann.join("malformed_hex.pbtxt"), br#"title: "bad\xZZ""#);
    write_file(&ann.join("malformed_oct.pbtxt"), br#"title: "bad\9""#);
    write_file(&ann.join("trailing_slash.pbtxt"), br#"title: "end\"#);
    write_file(
        &ann.join("long.pbtxt"),
        format!("title: \"{}\"", "x".repeat(75)).as_bytes(),
    );

    let mut meta = Metadata::default();
    let warnings = collect_antigravity(home.path(), &HostDirs::default(), None, &mut meta);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

    let title = |id| meta.get(&ag_key(id)).and_then(|r| r.title.as_deref());
    assert_eq!(title("octal"), Some("Café"));
    assert_eq!(title("hex"), Some("Café"));
    assert_eq!(title("escapes"), Some("a\"b\\c\nd\teé🚀"));
    assert_eq!(title("literal_utf8"), Some("Café 🚀"));
    assert_eq!(title("malformed_hex"), Some("bad\\xZZ"));
    assert_eq!(title("malformed_oct"), Some("bad\\9"));
    assert_eq!(title("trailing_slash"), None);
    assert_eq!(title("long").map(|t| t.chars().count()), Some(60));
}

#[test]
fn enforces_annotation_over_cli_over_brain_precedence() {
    let home = TempHome::new("ag_precedence");
    let cli_root = home.path().join(".gemini/antigravity-cli");
    let uuid_ann = "11111111-1111-1111-1111-111111111111";
    let uuid_cli = "22222222-2222-2222-2222-222222222222";
    let uuid_brain = "33333333-3333-3333-3333-333333333333";

    write_file(
        &cli_root.join(format!("annotations/{uuid_ann}.pbtxt")),
        br#"title: "From Annotation""#,
    );
    write_file(&cli_root.join(format!("conversations/{uuid_ann}.db")), b"");
    write_file(
        &cli_root.join(format!("brain/{uuid_ann}/notes.md")),
        b"# From Brain\n",
    );

    write_file(&cli_root.join(format!("conversations/{uuid_cli}.db")), b"");
    write_file(
        &cli_root.join(format!("brain/{uuid_cli}/notes.md")),
        b"# Brain Ignored\n",
    );

    write_file(
        &cli_root.join(format!("brain/{uuid_brain}/task.md")),
        b"intro\n# Brain Heading\n",
    );

    let mut meta = Metadata::default();
    let warnings = collect_antigravity(home.path(), &HostDirs::default(), None, &mut meta);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

    let title = |id| meta.get(&ag_key(id)).and_then(|r| r.title.as_deref());
    assert_eq!(title(uuid_ann), Some("From Annotation"));
    assert_eq!(title(uuid_cli), Some("(antigravity-cli)"));
    assert_eq!(title(uuid_brain), Some("Brain Heading"));
}

#[test]
fn extracts_conversation_spans_and_filters_stale_databases() {
    let home = TempHome::new("ag_spans");
    let conv = home.path().join(".gemini/antigravity/conversations");

    let active = conv.join("active-db.db");
    write_file(&active, b"");
    File::options()
        .write(true)
        .open(&active)
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_764_504_000))
        .unwrap();

    let stale = conv.join("stale-db.db");
    write_file(&stale, b"");
    File::options()
        .write(true)
        .open(&stale)
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_764_331_200))
        .unwrap();

    let since = parse_timestamp("2025-11-29T00:00:00Z");
    let mut meta = Metadata::default();
    let warnings = collect_antigravity(home.path(), &HostDirs::default(), since, &mut meta);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

    let active_rec = meta.get(&ag_key("active-db")).unwrap();
    assert_eq!(active_rec.updated, parse_timestamp("2025-11-30T12:00:00Z"));
    assert!(active_rec.started.is_some());
    assert!(active_rec.started.unwrap() <= active_rec.updated.unwrap());
    assert!(meta.get(&ag_key("stale-db")).is_none());
}

#[test]
fn clamps_started_to_updated_when_mtime_is_in_the_past() {
    let home = TempHome::new("ag_clamp_past");
    let conv = home.path().join(".gemini/antigravity/conversations");
    let past_db = conv.join("past-db.db");
    write_file(&past_db, b"");
    // 2020-01-01T00:00:00Z — strictly before any runner's current birthtime.
    File::options()
        .write(true)
        .open(&past_db)
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_577_836_800))
        .unwrap();

    let mut meta = Metadata::default();
    let warnings = collect_antigravity(home.path(), &HostDirs::default(), None, &mut meta);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

    let rec = meta.get(&ag_key("past-db")).unwrap();
    assert_eq!(rec.updated, parse_timestamp("2020-01-01T00:00:00Z"));
    assert!(rec.started.is_some());
    assert!(rec.started.unwrap() <= rec.updated.unwrap());
}

#[test]
fn unreadable_annotation_and_brain_files_warn_without_aborting() {
    let home = TempHome::new("ag_r05");
    let root = home.path().join(".gemini/antigravity");
    let good_uuid = "44444444-4444-4444-4444-444444444444";

    write_file(
        &root.join("annotations/good.pbtxt"),
        br#"title: "Good Annotation""#,
    );
    write_file(
        &root.join(format!("brain/{good_uuid}/task.md")),
        b"# Good Brain\n",
    );

    #[cfg(unix)]
    {
        let bad_uuid = "55555555-5555-5555-5555-555555555555";
        fs::create_dir_all(root.join("annotations")).unwrap();
        std::os::unix::fs::symlink(
            root.join("annotations/missing.pbtxt"),
            root.join("annotations/broken.pbtxt"),
        )
        .unwrap();
        fs::create_dir_all(root.join(format!("brain/{bad_uuid}"))).unwrap();
        std::os::unix::fs::symlink(
            root.join(format!("brain/{bad_uuid}/missing.md")),
            root.join(format!("brain/{bad_uuid}/broken.md")),
        )
        .unwrap();
    }

    let mut meta = Metadata::default();
    let warnings = collect_antigravity(home.path(), &HostDirs::default(), None, &mut meta);
    assert_eq!(
        meta.get(&ag_key("good")).unwrap().title.as_deref(),
        Some("Good Annotation")
    );
    assert_eq!(
        meta.get(&ag_key(good_uuid)).unwrap().title.as_deref(),
        Some("Good Brain")
    );
    #[cfg(unix)]
    {
        assert_eq!(warnings.len(), 2, "expected 2 warnings, got: {warnings:?}");
        assert!(warnings.iter().any(|w| w.contains("broken.pbtxt")));
        assert!(warnings.iter().any(|w| w.contains("broken.md")));
    }
    #[cfg(not(unix))]
    let _ = &warnings;
}

fn write_swarm_db(path: &Path, table_sql: &str, payload: Option<&[u8]>) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let con = rusqlite::Connection::open(path).unwrap();
    con.execute_batch(table_sql).unwrap();
    if let Some(bytes) = payload {
        con.execute(
            "INSERT INTO trajectory_metadata_blob (data) VALUES (?1)",
            [bytes],
        )
        .unwrap();
    }
}

#[test]
fn extracts_swarm_worker_title_from_sqlite_and_respects_precedence() {
    let home = TempHome::new("ag_swarm");
    let ide_root = home.path().join(".gemini/antigravity");
    let cli_root = home.path().join(".gemini/antigravity-cli");

    write_swarm_db(
        &ide_root.join("conversations/swarm-only.db"),
        "CREATE TABLE trajectory_metadata_blob (data BLOB);",
        Some(b"\x02\x0aalpha_worker-1.0\x42\x10\x05Native swarm worker\x00"),
    );

    write_file(
        &cli_root.join("annotations/ann-wins.pbtxt"),
        br#"title: "Annotation Wins""#,
    );
    write_swarm_db(
        &cli_root.join("conversations/ann-wins.db"),
        "CREATE TABLE trajectory_metadata_blob (data BLOB);",
        Some(b"\x08beta-worker\x42Native swarm worker"),
    );

    write_swarm_db(
        &cli_root.join("conversations/cli-fallback.db"),
        "CREATE TABLE trajectory_metadata_blob (data BLOB);",
        Some(b"ordinary metadata without swarm marker"),
    );

    let mut meta = Metadata::default();
    let warnings = collect_antigravity(home.path(), &HostDirs::default(), None, &mut meta);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

    let title = |id| meta.get(&ag_key(id)).and_then(|r| r.title.as_deref());
    assert_eq!(title("swarm-only"), Some("Swarm worker: alpha_worker-1.0"));
    assert_eq!(title("ann-wins"), Some("Annotation Wins"));
    assert_eq!(title("cli-fallback"), Some("(antigravity-cli)"));
}

#[test]
fn corrupt_and_missing_table_databases_retain_spans_without_aborting() {
    let home = TempHome::new("ag_bad_db");
    let conv = home.path().join(".gemini/antigravity/conversations");

    write_file(&conv.join("corrupt.db"), b"not a sqlite database");
    write_swarm_db(
        &conv.join("wrong-table.db"),
        "CREATE TABLE other_table (id INTEGER);",
        None,
    );
    write_swarm_db(
        &conv.join("valid-swarm.db"),
        "CREATE TABLE trajectory_metadata_blob (data BLOB);",
        Some(b"\x05gamma-2\x42\x01\x02Native swarm worker"),
    );

    let mut meta = Metadata::default();
    let warnings = collect_antigravity(home.path(), &HostDirs::default(), None, &mut meta);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

    for id in ["corrupt", "wrong-table", "valid-swarm"] {
        let rec = meta.get(&ag_key(id)).expect("span should be recorded");
        assert!(rec.started.is_some(), "{id} missing started");
        assert!(rec.updated.is_some(), "{id} missing updated");
    }
    assert_eq!(
        meta.get(&ag_key("corrupt"))
            .and_then(|r| r.title.as_deref()),
        None
    );
    assert_eq!(
        meta.get(&ag_key("wrong-table"))
            .and_then(|r| r.title.as_deref()),
        None
    );
    assert_eq!(
        meta.get(&ag_key("valid-swarm"))
            .and_then(|r| r.title.as_deref()),
        Some("Swarm worker: gamma-2")
    );
}

#[test]
fn extracts_parent_id_from_trajectory_metadata_blob_and_ignores_self_links() {
    let home = TempHome::new("ag_parent_id");
    let conv = home.path().join(".gemini/antigravity/conversations");

    let root = "11111111-1111-1111-1111-111111111111";
    let subagent = "22222222-2222-2222-2222-222222222222";
    let nested_subagent = "33333333-3333-3333-3333-333333333333";
    let self_link = "44444444-4444-4444-4444-444444444444";
    let malformed = "55555555-5555-5555-5555-555555555555";

    write_swarm_db(
        &conv.join(format!("{root}.db")),
        "CREATE TABLE trajectory_metadata_blob (data BLOB);",
        Some(b"plain root metadata"),
    );

    let mut subagent_blob = b"\x00\x01\x2a\x24".to_vec();
    subagent_blob.extend_from_slice(root.as_bytes());
    subagent_blob.extend_from_slice(b"\x32\x24");
    subagent_blob.extend_from_slice(root.as_bytes());
    write_swarm_db(
        &conv.join(format!("{subagent}.db")),
        "CREATE TABLE trajectory_metadata_blob (data BLOB);",
        Some(&subagent_blob),
    );

    let mut nested_subagent_blob = b"\x2a\x24".to_vec();
    nested_subagent_blob.extend_from_slice(subagent.as_bytes());
    nested_subagent_blob.extend_from_slice(b"\x32\x24");
    nested_subagent_blob.extend_from_slice(root.as_bytes());
    write_swarm_db(
        &conv.join(format!("{nested_subagent}.db")),
        "CREATE TABLE trajectory_metadata_blob (data BLOB);",
        Some(&nested_subagent_blob),
    );

    let mut self_blob = b"\x2a\x24".to_vec();
    self_blob.extend_from_slice(self_link.as_bytes());
    self_blob.extend_from_slice(b"\x32\x24");
    self_blob.extend_from_slice(self_link.as_bytes());
    write_swarm_db(
        &conv.join(format!("{self_link}.db")),
        "CREATE TABLE trajectory_metadata_blob (data BLOB);",
        Some(&self_blob),
    );

    let mut bad_blob = b"\x2a\x24".to_vec();
    bad_blob.extend_from_slice(b"11111111-1111-1111-1111-11111111111G");
    bad_blob.extend_from_slice(b"\x32\x24");
    bad_blob.extend_from_slice(root.as_bytes());
    bad_blob.extend_from_slice(b"\x2a\x24");
    bad_blob.extend_from_slice(b"11111111-1111-1111-1111-111111111111");
    bad_blob.extend_from_slice(b"\x33\x24");
    bad_blob.extend_from_slice(root.as_bytes());
    write_swarm_db(
        &conv.join(format!("{malformed}.db")),
        "CREATE TABLE trajectory_metadata_blob (data BLOB);",
        Some(&bad_blob),
    );

    let mut meta = Metadata::default();
    let warnings = collect_antigravity(home.path(), &HostDirs::default(), None, &mut meta);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

    assert_eq!(meta.get(&ag_key(root)).unwrap().parent_id, None);
    assert_eq!(
        meta.get(&ag_key(subagent)).unwrap().parent_id.as_deref(),
        Some(root)
    );
    assert_eq!(
        meta.get(&ag_key(nested_subagent))
            .unwrap()
            .parent_id
            .as_deref(),
        Some(subagent)
    );
    assert_eq!(meta.root_of(&ag_key(nested_subagent)), ag_key(root));
    assert_eq!(meta.get(&ag_key(self_link)).unwrap().parent_id, None);
    assert_eq!(meta.get(&ag_key(malformed)).unwrap().parent_id, None);
}

#[test]
fn conflicting_worker_claims_across_data_roots_leave_the_worker_separate() {
    let home = TempHome::new("conflicting_worker");
    let worker = "cccccccc-cccc-cccc-cccc-cccccccccccc";
    for (root, parent) in [
        ("antigravity", "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"),
        ("antigravity-cli", "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb"),
    ] {
        let conv = home.path().join(".gemini").join(root).join("conversations");
        fs::create_dir_all(&conv).unwrap();
        let db = rusqlite::Connection::open(conv.join(format!("{parent}.db"))).unwrap();
        db.execute_batch("CREATE TABLE steps (step_type INTEGER, step_payload BLOB);")
            .unwrap();
        let payload = format!(
            r#"{{"Arguments":{{}},"ServerName":"telra_workers","ToolName":"spawn_worker"}}
{{"content":[],"structuredContent":{{"worker_id":"one","workers":[
{{"worker_id":"one","session_id":"{worker}"}}]}}}}"#
        );
        db.execute("INSERT INTO steps VALUES (132, ?1)", [payload.as_bytes()])
            .unwrap();
    }
    let mut meta = Metadata::default();
    let warnings = collect_antigravity(home.path(), &HostDirs::default(), None, &mut meta);
    assert!(warnings.is_empty());
    assert_eq!(meta.root_of(&ag_key(worker)), ag_key(worker));
}

#[test]
fn worker_links_require_a_matching_spawn_result_and_preserve_native_parents() {
    let home = TempHome::new("worker_links");
    let conv = home.path().join(".gemini/antigravity/conversations");
    fs::create_dir_all(&conv).unwrap();
    let parent = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
    let subagent = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb";
    let other = "cccccccc-cccc-cccc-cccc-cccccccccccc";
    let native = "dddddddd-dddd-dddd-dddd-dddddddddddd";
    let link = format!("\x2a\x24{native}\x32\x24{native}");
    write_swarm_db(
        &conv.join(format!("{subagent}.db")),
        "CREATE TABLE trajectory_metadata_blob (data BLOB);",
        Some(link.as_bytes()),
    );
    let db = rusqlite::Connection::open(conv.join(format!("{parent}.db"))).unwrap();
    db.execute_batch("CREATE TABLE steps (step_type INTEGER, step_payload BLOB);")
        .unwrap();
    let spawned = "eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee";
    for (server, worker) in [
        ("tether_workers", "one"),
        ("other", "two"),
        ("telra_workers", "three"),
    ] {
        let payload = format!(
            r#"{{"Arguments":{{}},"ServerName":"{server}","ToolName":"spawn_worker"}}
{{"_meta":{{}},"content":[],"structuredContent":{{"worker_id":"{worker}","workers":[
{{"worker_id":"one","session_id":"{subagent}"}},
{{"worker_id":"two","session_id":"{other}"}},
{{"worker_id":"three","session_id":"{spawned}"}}]}}}}"#
        );
        db.execute("INSERT INTO steps VALUES (132, ?1)", [payload.as_bytes()])
            .unwrap();
    }
    drop(db);
    let mut meta = Metadata::default();
    let warnings = collect_antigravity(home.path(), &HostDirs::default(), None, &mut meta);
    assert!(warnings.is_empty());
    assert_eq!(meta.root_of(&ag_key(subagent)), ag_key(native));
    assert_eq!(meta.root_of(&ag_key(other)), ag_key(other));
    assert_eq!(meta.root_of(&ag_key(spawned)), ag_key(parent));
}

#[test]
fn worker_links_use_the_snapshot_after_a_direct_result_without_a_session() {
    let home = TempHome::new("worker_snapshot");
    let conv = home.path().join(".gemini/antigravity/conversations");
    fs::create_dir_all(&conv).unwrap();
    let parent = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
    let subagent = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb";
    let db = rusqlite::Connection::open(conv.join(format!("{parent}.db"))).unwrap();
    db.execute_batch("CREATE TABLE steps (step_type INTEGER, step_payload BLOB);")
        .unwrap();
    let payload = format!(
        r#"{{"Arguments":{{}},"ServerName":"telra_workers","ToolName":"spawn_worker"}}
{{"worker_id":"one","conversation_id":"{parent}"}}
{{"content":[],"structuredContent":{{"worker_id":"one","workers":[
{{"worker_id":"one","session_id":"{subagent}"}}]}}}}"#
    );
    db.execute("INSERT INTO steps VALUES (132, ?1)", [payload.as_bytes()])
        .unwrap();
    drop(db);
    let mut meta = Metadata::default();
    collect_antigravity(home.path(), &HostDirs::default(), None, &mut meta);
    assert_eq!(meta.root_of(&ag_key(subagent)), ag_key(parent));
}

#[test]
fn time_window_preserves_stale_antigravity_subagent_under_active_root() {
    let home = TempHome::new("ag_stale_tree");
    let conv = home.path().join(".gemini/antigravity/conversations");

    let root = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
    let stale_subagent = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb";
    let unrelated_stale = "cccccccc-cccc-cccc-cccc-cccccccccccc";

    let root_db = conv.join(format!("{root}.db"));
    write_swarm_db(
        &root_db,
        "CREATE TABLE trajectory_metadata_blob (data BLOB);",
        Some(b"active root"),
    );
    File::options()
        .write(true)
        .open(&root_db)
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_764_504_000))
        .unwrap();

    let mut subagent_blob = b"\x09stale-sub\x42Native swarm worker\x2a\x24".to_vec();
    subagent_blob.extend_from_slice(root.as_bytes());
    subagent_blob.extend_from_slice(b"\x32\x24");
    subagent_blob.extend_from_slice(root.as_bytes());
    let subagent_db = conv.join(format!("{stale_subagent}.db"));
    write_swarm_db(
        &subagent_db,
        "CREATE TABLE trajectory_metadata_blob (data BLOB);",
        Some(&subagent_blob),
    );
    File::options()
        .write(true)
        .open(&subagent_db)
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_764_331_200))
        .unwrap();

    let unrelated_db = conv.join(format!("{unrelated_stale}.db"));
    write_swarm_db(
        &unrelated_db,
        "CREATE TABLE trajectory_metadata_blob (data BLOB);",
        Some(b"unrelated stale"),
    );
    File::options()
        .write(true)
        .open(&unrelated_db)
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_764_331_200))
        .unwrap();

    let since = parse_timestamp("2025-11-29T00:00:00Z");
    let mut meta = Metadata::default();
    let warnings = collect_antigravity(home.path(), &HostDirs::default(), since, &mut meta);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

    let subagent_rec = meta
        .get(&ag_key(stale_subagent))
        .expect("stale subagent kept");
    assert_eq!(subagent_rec.parent_id.as_deref(), Some(root));
    assert_eq!(
        subagent_rec.updated,
        parse_timestamp("2025-11-28T12:00:00Z")
    );
    assert!(subagent_rec.started.is_some());
    assert_eq!(
        subagent_rec.title.as_deref(),
        Some("Swarm worker: stale-sub")
    );
    assert!(meta.get(&ag_key(unrelated_stale)).is_none());
}

#[test]
fn brain_title_ignores_uuids_in_folders_above_the_brain_directory() {
    const HOME_UUID: &str = "11111111-1111-4111-8111-111111111111";
    const CONVERSATION: &str = "22222222-2222-4222-8222-222222222222";
    let temp = TempHome::new("ag_brain_uuid");
    let home = temp.path().join(HOME_UUID);
    write_file(
        &home.join(format!(".gemini/antigravity/brain/{CONVERSATION}/plan.md")),
        b"# Planned work\n",
    );

    let mut meta = Metadata::default();
    let warnings = collect_antigravity(&home, &HostDirs::default(), None, &mut meta);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

    let title = |id| meta.get(&ag_key(id)).and_then(|r| r.title.as_deref());
    assert_eq!(title(CONVERSATION), Some("Planned work"));
}

fn annotate(root: &Path, id: &str) {
    write_file(
        &root.join(format!("annotations/{id}.pbtxt")),
        format!("title: \"{id}\"").as_bytes(),
    );
}

fn collected_titles(home: &Path, hosts: &HostDirs, ids: &[&str]) -> Vec<String> {
    let mut meta = Metadata::default();
    let warnings = collect_antigravity(home, hosts, None, &mut meta);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    ids.iter()
        .filter_map(|id| meta.get(&ag_key(id))?.title.clone())
        .collect()
}

#[test]
fn reads_orca_slots_in_every_platform_data_directory() {
    let home = TempHome::new("ag_orca");
    let slots = [
        ("Library/Application Support/orca/agy-sessions/a", "mac"),
        (".config/orca/agy-sessions/b", "linux"),
        ("AppData/Roaming/orca/agy-sessions/c", "windows"),
        (".gemini/sessions/d", "other-drive"),
    ];
    for (slot, id) in slots {
        annotate(&home.path().join(slot), id);
    }

    let ids = slots.map(|(_, id)| id);
    assert_eq!(
        collected_titles(home.path(), &HostDirs::default(), &ids),
        ids
    );
}

#[test]
fn reads_t3_code_profiles_and_config_antigravity() {
    let home = TempHome::new("ag_t3");
    let roots = [
        (
            ".t3/userdata/providers/antigravity/p/antigravity-acp",
            "t3-user",
        ),
        (".t3/dev/providers/antigravity/p/antigravity-acp", "t3-dev"),
        (".config/antigravity", "config"),
    ];
    for (root, id) in roots {
        annotate(&home.path().join(root), id);
    }

    let ids = roots.map(|(_, id)| id);
    assert_eq!(
        collected_titles(home.path(), &HostDirs::default(), &ids),
        ids
    );
}

#[test]
fn reads_folders_named_by_host_settings() {
    let home = TempHome::new("ag_host_settings");
    let moved = TempHome::new("ag_moved");
    let roots = [
        ("xdg/antigravity", "xdg"),
        ("xdg/orca/agy-sessions/s", "xdg-orca"),
        ("appdata/orca/agy-sessions/s", "appdata"),
        ("orca-data/agy-sessions/s", "orca"),
        ("t3/userdata/providers/antigravity/p/antigravity-acp", "t3"),
    ];
    for (root, id) in roots {
        annotate(&moved.path().join(root), id);
    }
    let hosts = HostDirs {
        xdg_config_home: Some(moved.path().join("xdg")),
        app_data: Some(moved.path().join("appdata")),
        orca_user_data: Some(moved.path().join("orca-data")),
        t3code_home: Some(moved.path().join("t3")),
    };

    let ids = roots.map(|(_, id)| id);
    assert_eq!(collected_titles(home.path(), &hosts, &ids), ids);
}

#[test]
fn expands_a_leading_tilde_in_orca_and_t3_code_settings() {
    let home = TempHome::new("ag_tilde");
    annotate(&home.path().join("orca-data/agy-sessions/s"), "orca");
    annotate(
        &home
            .path()
            .join("t3/userdata/providers/antigravity/p/antigravity-acp"),
        "t3",
    );
    let hosts = HostDirs {
        orca_user_data: Some(PathBuf::from("~/orca-data")),
        // T3 Code also accepts a backslash after the tilde.
        t3code_home: Some(PathBuf::from(r"~\t3")),
        ..HostDirs::default()
    };

    assert_eq!(
        collected_titles(home.path(), &hosts, &["orca", "t3"]),
        ["orca", "t3"]
    );
}

#[cfg(unix)]
#[test]
fn reads_a_root_reached_by_two_paths_only_once() {
    let home = TempHome::new("ag_dedupe");
    let annotations = home.path().join(".gemini/antigravity/annotations");
    write_file(&annotations.join("broken.pbtxt/keep"), b"");
    fs::create_dir_all(home.path().join(".config")).unwrap();
    std::os::unix::fs::symlink(
        home.path().join(".gemini/antigravity"),
        home.path().join(".config/antigravity"),
    )
    .unwrap();

    let mut meta = Metadata::default();
    let warnings = collect_antigravity(home.path(), &HostDirs::default(), None, &mut meta);
    assert_eq!(warnings.len(), 1, "one unreadable file: {warnings:?}");
}

#[test]
fn transcript_commands_link_all_three_agents_only_with_a_verified_execution() {
    use agburn::launch::Launches;
    let home = TempHome::new("commands");
    let root = home.path().join(".gemini/antigravity");
    let owner = "11111111-1111-1111-1111-111111111111";
    let path = root.join(format!(
        "brain/{owner}/.system_generated/logs/transcript.jsonl"
    ));
    let conv = root.join("conversations");
    fs::create_dir_all(&conv).unwrap();
    let db = rusqlite::Connection::open(conv.join(format!("{owner}.db"))).unwrap();
    db.execute_batch(
        "CREATE TABLE steps (idx INTEGER, step_type INTEGER, status INTEGER, step_payload BLOB);",
    )
    .unwrap();
    #[cfg(not(windows))]
    let folder = PathBuf::from("/work/repo");
    #[cfg(windows)]
    let folder = PathBuf::from("C:/work/repo");
    let encode = |tag: u8, value: &[u8]| {
        let mut field = vec![tag, u8::try_from(value.len()).unwrap()];
        field.extend_from_slice(value);
        field
    };
    let output = r#"{"step_index":2,"type":"GENERIC","status":"DONE","source":"MODEL","exit_code":0,"created_at":"2026-01-01T00:00:01Z","content":"Created At: 2026-01-01T00:00:01Z\nCompleted At: 2026-01-01T00:00:03Z\nCommand exited with code 0."}"#;
    let at = parse_timestamp("2026-01-01T00:00:02Z").unwrap();
    for (agent, command) in [
        (Agent::Antigravity, "agy -p sample"),
        (Agent::Antigravity, "run-agy-subagent --prompt-file sample"),
        (Agent::Codex, "codex exec sample"),
        (Agent::Claude, "claude -p sample"),
        (Agent::Claude, "claude --help | grep -- --print"),
        (Agent::Claude, "claude --version && mkdir -p build"),
        (Agent::Claude, "claude -- -p"),
        (
            Agent::Antigravity,
            r#"node -e 'spawn("agy", ["acp", "--quiet"])'"#,
        ),
        (Agent::Codex, "rg codex src"),
        (Agent::Antigravity, r#"echo 'spawn("agy", ["acp"])'"#),
        (Agent::Antigravity, r#"echo "test && agy -p sample""#),
        (Agent::Antigravity, "set -o pipefail && agy -p sample"),
        (
            Agent::Antigravity,
            r#"quiet-run --timeout 25 node -e 'spawn("agy", ["acp"])'"#,
        ),
    ] {
        let mut execution = encode(0x32, command.as_bytes());
        execution.extend(encode(0x3a, folder.to_str().unwrap().as_bytes()));
        let mut payload = vec![0x08, 132, 1, 0x20, 3, 0xe2, 8];
        let result = encode(0x12, &encode(0x32, &encode(0x12, &execution)));
        payload.push(u8::try_from(result.len()).unwrap());
        payload.extend(result);
        db.execute("DELETE FROM steps", []).unwrap();
        db.execute("INSERT INTO steps VALUES (2, 132, 3, ?1)", [payload])
            .unwrap();
        let encoded = serde_json::to_string(&serde_json::to_string(command).unwrap()).unwrap();
        let planner = format!(
            r#"{{"step_index":1,"type":"PLANNER_RESPONSE","status":"DONE","source":"MODEL","tool_calls":[{{"name":"run_command","args":{{"CommandLine":{encoded}}}}}]}}"#
        );
        for (result, expected) in [(output, true), ("{}", false), ("", false)] {
            write_file(&path, format!("{planner}\n{result}").as_bytes());
            let mut meta = Metadata::default();
            let mut facts = Launches::new(home.path().into(), std::env::temp_dir());
            let child = SessionKey {
                agent,
                id: "child".into(),
            };
            facts.start(child.clone(), at, folder.clone());
            let unrelated = SessionKey {
                agent: if agent == Agent::Claude {
                    Agent::Codex
                } else {
                    Agent::Claude
                },
                id: "unrelated".into(),
            };
            facts.start(unrelated.clone(), at, folder.clone());
            meta.launches = Some(facts);
            collect_antigravity(home.path(), &HostDirs::default(), None, &mut meta);
            let facts = meta.launches.unwrap();
            assert_eq!(facts.launcher(&unrelated), None);
            assert_eq!(
                facts.launcher(&child),
                (expected
                    && !command.starts_with("rg")
                    && !command.starts_with("echo")
                    && !command.starts_with("claude --"))
                .then(|| ag_key(owner))
                .as_ref()
            );
        }
    }
}

#[test]
fn worker_starts_are_excluded_after_parent_discovery() {
    use agburn::launch::{Command, Launches};
    let home = TempHome::new("worker-launch");
    let conv = home.path().join(".gemini/antigravity/conversations");
    fs::create_dir_all(&conv).unwrap();
    let parent = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
    let caller = rusqlite::Connection::open(conv.join(format!("{parent}.db"))).unwrap();
    caller
        .execute_batch("CREATE TABLE steps (step_type INTEGER, step_payload BLOB);")
        .unwrap();
    let mut facts = Launches::new(home.path().into(), std::env::temp_dir());
    let at = parse_timestamp("2026-01-01T00:00:02Z").unwrap();
    let folder = home.path().join("repo");
    facts.command(Command {
        owner: ag_key("launcher"),
        started: at,
        ended: Some(at),
        folder: folder.clone(),
        text: "agy -p test".into(),
    });
    let workers = [
        ("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb", "native"),
        ("cccccccc-cccc-cccc-cccc-cccccccccccc", "telra_workers"),
        ("dddddddd-dddd-dddd-dddd-dddddddddddd", "tether_workers"),
    ];
    for (id, server) in workers {
        facts.start(ag_key(id), at, folder.clone());
        let path = conv.join(format!("{id}.db"));
        if server == "native" {
            let link = format!("*${parent}2${parent}");
            write_swarm_db(
                &path,
                "CREATE TABLE trajectory_metadata_blob (data BLOB);",
                Some(link.as_bytes()),
            );
        } else {
            rusqlite::Connection::open(path).unwrap();
            let payload = format!(
                r#"{{"Arguments":{{}},"ServerName":"{server}","ToolName":"spawn_worker"}}
{{"worker_id":"one","conversation_id":"room","session_id":"{id}"}}"#
            );
            caller
                .execute("INSERT INTO steps VALUES (132, ?1)", [payload.as_bytes()])
                .unwrap();
        }
    }
    let mut meta = Metadata::default();
    meta.launches = Some(facts);
    collect_antigravity(home.path(), &HostDirs::default(), None, &mut meta);
    for (id, _) in workers {
        assert_eq!(meta.root_of(&ag_key(id)), ag_key(parent));
        assert_eq!(meta.launches.as_ref().unwrap().launcher(&ag_key(id)), None);
    }
}
