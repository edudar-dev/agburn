use agburn::metadata::Agent;
use agburn::pricing::command::{session_command, session_command_for_agent};
use std::ffi::OsString;
use std::path::Path;

fn executable() -> &'static Path {
    if cfg!(windows) {
        Path::new(r"C:\Native tools\agburn.exe")
    } else {
        Path::new("/Native tools/agburn")
    }
}

#[test]
fn default_uses_the_sibling_native_helper() {
    let command = session_command(None, executable()).unwrap();
    let helper = if cfg!(windows) {
        "ccusage.exe"
    } else {
        "ccusage"
    };
    assert_eq!(command.program, executable().with_file_name(helper));
    assert_eq!(command.args, ["session", "--json"]);
}

#[test]
fn override_preserves_posix_shlex_arguments() {
    let cases: &[(&str, &[&str])] = &[
        ("ccusage --offline", &["ccusage", "--offline"]),
        ("\tccusage\r\n--offline  ", &["ccusage", "--offline"]),
        (
            r#"'/Native tools/cc usage' "two words" a\ b"#,
            &["/Native tools/cc usage", "two words", "a b"],
        ),
        (r#"cc '' "" a"b"'c' ""tail"#, &["cc", "", "", "abc", "tail"]),
        (r#"cc "a\"b" "a\\b" 'a\b'"#, &["cc", "a\"b", "a\\b", "a\\b"]),
        (
            r#"cc "a\$b" "a\`b" "a\qb""#,
            &["cc", "a\\$b", "a\\`b", "a\\qb"],
        ),
        ("cc a\\\nb \"a\\\nb\"", &["cc", "a\nb", "a\\\nb"]),
        ("cc a\u{b}b a\u{a0}b", &["cc", "a\u{b}b", "a\u{a0}b"]),
        (
            r#"cc #literal $HOME ~/*.json ; | > $(echo) `id`"#,
            &[
                "cc", "#literal", "$HOME", "~/*.json", ";", "|", ">", "$(echo)", "`id`",
            ],
        ),
        ("'résumé helper' 東京", &["résumé helper", "東京"]),
    ];
    for (value, expected) in cases {
        let command = session_command(Some(value), Path::new("unused")).unwrap();
        assert_eq!(command.program, OsString::from(expected[0]), "{value:?}");
        let mut args: Vec<OsString> = expected[1..].iter().map(OsString::from).collect();
        args.extend([OsString::from("session"), OsString::from("--json")]);
        assert_eq!(command.args, args, "{value:?}");
    }
}

#[test]
fn invalid_overrides_explain_how_to_fix_the_setting() {
    for (value, reason) in [
        ("", "nonempty program"),
        (" \t\r\n", "nonempty program"),
        ("''", "nonempty program"),
        ("\"\" argument", "nonempty program"),
        ("cc 'oops", "unmatched quote"),
        ("cc \"oops", "unmatched quote"),
        ("cc trailing\\", "trailing escape"),
        ("cc \"trailing\\", "trailing escape"),
        ("cc\0usage", "NUL"),
        ("cc argument\0", "NUL"),
    ] {
        let error = session_command(Some(value), executable()).unwrap_err();
        assert!(error.contains("AGBURN_CCUSAGE"), "{error}");
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn default_rejects_paths_without_an_absolute_executable_location() {
    for path in ["", "agburn", "relative/agburn", "/"] {
        let error = session_command(None, Path::new(path)).unwrap_err();
        assert!(error.contains("absolute executable path"), "{error}");
        assert!(error.contains("AGBURN_CCUSAGE"), "{error}");
    }
}

#[cfg(unix)]
#[test]
fn default_preserves_non_utf8_paths() {
    use std::os::unix::ffi::OsStringExt;
    use std::path::PathBuf;

    let path = PathBuf::from(OsString::from_vec(b"/native\xff/agburn".to_vec()));
    let command = session_command(None, &path).unwrap();
    assert_eq!(command.program.into_vec(), b"/native\xff/ccusage");
}

#[test]
fn default_rejects_nul_in_the_executable_path() {
    let path = executable().with_file_name("agburn\0");
    let error = session_command(None, &path).unwrap_err();
    assert!(error.contains("NUL"), "{error}");
}

#[test]
fn session_command_for_agent_appends_source_only_when_selected() {
    for (agent, expected_source) in [
        (Agent::Claude, "claude"),
        (Agent::Codex, "codex"),
        (Agent::Antigravity, "antigravity"),
    ] {
        let command = session_command_for_agent(None, executable(), Some(agent)).unwrap();
        assert_eq!(
            command.args,
            ["session", "--json", "--source", expected_source]
        );

        let overridden =
            session_command_for_agent(Some("ccusage --offline"), Path::new("unused"), Some(agent))
                .unwrap();
        assert_eq!(
            overridden.args,
            [
                "--offline",
                "session",
                "--json",
                "--source",
                expected_source
            ]
        );
    }

    let all_command = session_command_for_agent(None, executable(), None).unwrap();
    assert_eq!(all_command.args, ["session", "--json"]);
}
