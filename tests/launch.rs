use agburn::launch::{Command, Launches};
use agburn::metadata::{Agent, SessionKey};
use agburn::timestamps::{Timestamp, parse_timestamp};
use std::path::PathBuf;

fn key(id: &str) -> SessionKey {
    SessionKey {
        agent: Agent::Codex,
        id: id.into(),
    }
}

fn at(second: u8) -> Timestamp {
    parse_timestamp(&format!("2026-01-01T00:00:{second:02}Z")).unwrap()
}

fn path(folder: &str) -> PathBuf {
    if cfg!(windows) {
        format!("C:{folder}").into()
    } else {
        folder.into()
    }
}

fn command(id: &str, folder: &str) -> Command {
    Command {
        owner: key(id),
        started: at(1),
        ended: Some(at(3)),
        folder: path(folder),
        text: "run".into(),
    }
}

fn starts() -> Launches {
    let mut facts = Launches::new(path("/home/user"), path("/tmp"));
    facts.start(key("child"), at(2), path("/home/user/repo/src"));
    facts
}

#[test]
fn closest_folder_wins_and_only_distinct_owners_tie() {
    let mut facts = starts();
    facts.command(command("parent", "/home/user/repo"));
    assert_eq!(facts.launcher(&key("child")), Some(&key("parent")));
    let mut named = command("near", "/tmp");
    named.text = format!("run --dir='{}'", path("/home/user/repo/src").display());
    facts.command(named);
    assert_eq!(facts.launcher(&key("child")), Some(&key("near")));
    facts.command(command("near", "/home/user/repo/src"));
    assert_eq!(facts.launcher(&key("child")), Some(&key("near")));
    facts.command(command("other", "/home/user/repo/src"));
    assert_eq!(facts.launcher(&key("child")), None);
}

#[test]
fn quoted_and_escaped_path_arguments_must_match_the_entire_folder() {
    let mut facts = starts();
    let folder = path("/home/user/repo/src");
    let mut named = command("sibling", "/tmp");
    named.text = format!("agy --dir='{} copy'", folder.display());
    facts.command(named);
    let mut escaped = command("escaped", "/tmp");
    escaped.text = format!("agy --dir={}\\ copy", folder.display());
    facts.command(escaped);
    assert_eq!(facts.launcher(&key("child")), None);
    let mut exact = command("exact", "/tmp");
    exact.text = format!("agy --dir='{}'", folder.display());
    facts.command(exact);
    assert_eq!(facts.launcher(&key("child")), Some(&key("exact")));
}

#[test]
fn broad_unrelated_self_and_unbounded_commands_do_not_match() {
    let mut facts = starts();
    let folder = "/home/user/repo/src";
    facts.command(command("child", folder));
    for broad in [
        "/",
        "/home/user",
        "/home",
        "/home/user/rep",
        "/home/user/repo/src-other",
    ] {
        facts.command(command("other", broad));
    }
    facts.command(Command {
        ended: None,
        ..command("running", folder)
    });
    facts.command(Command {
        ended: Some(at(1)),
        ..command("early", folder)
    });
    facts.command(Command {
        started: at(3),
        ..command("late", folder)
    });
    facts.start(key("temp"), at(2), path("/tmp/test"));
    facts.command(command("broad", "/tmp"));
    assert_eq!(facts.launcher(&key("child")), None);
    assert_eq!(facts.launcher(&key("temp")), None);
}
