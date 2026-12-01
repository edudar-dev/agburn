use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use agburn::metadata::{Agent, Metadata, SessionKey};
use agburn::providers::collect_antigravity;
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
    let warnings = collect_antigravity(home.path(), None, &mut meta);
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
    let warnings = collect_antigravity(home.path(), None, &mut meta);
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
    let warnings = collect_antigravity(home.path(), since, &mut meta);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

    let active_rec = meta.get(&ag_key("active-db")).unwrap();
    assert_eq!(active_rec.updated, parse_timestamp("2025-11-30T12:00:00Z"));
    assert!(active_rec.started.is_some());
    assert!(active_rec.started.unwrap() <= active_rec.updated.unwrap());
    assert!(meta.get(&ag_key("stale-db")).is_none());
}

#[test]
fn unreadable_annotation_and_brain_files_warn_without_aborting() {
    let home = TempHome::new("ag_r05");
    let root = home.path().join(".gemini/antigravity");
    let good_uuid = "44444444-4444-4444-4444-444444444444";
    let bad_uuid = "55555555-5555-5555-5555-555555555555";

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
    let warnings = collect_antigravity(home.path(), None, &mut meta);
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
}
