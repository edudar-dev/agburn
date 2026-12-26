#[path = "pricing/command.rs"]
mod command;

#[path = "pricing/numbers.rs"]
mod numbers;

#[cfg(windows)]
#[path = "pricing/windows.rs"]
mod windows;

#[path = "pricing/process.rs"]
mod process;

#[path = "pricing/session.rs"]
mod session;

use agburn::pricing::parse_sessions;
use serde_json::json;

#[test]
fn raw_array_preserves_session_fields_and_order() {
    let output = r#"[{"period":"one","extra":{"future":[true,null]}},{"period":"two"}]"#;
    let sessions = parse_sessions(output).unwrap();
    assert_eq!(
        json!(sessions),
        serde_json::from_str::<serde_json::Value>(output).unwrap()
    );
}

#[test]
fn supported_envelopes_extract_objects_ignoring_totals() {
    for key in ["session", "sessions", "data"] {
        let output = json!({key: [{"period":"one"}], "totals":{"totalCost":12}});
        assert_eq!(
            json!(parse_sessions(&output.to_string()).unwrap()),
            json!([{"period":"one"}])
        );
    }
}

#[test]
fn empty_arrays_are_successful_reports() {
    for output in [
        "[]",
        r#"{"session":[]}"#,
        r#"{"sessions":[]}"#,
        r#"{"data":[]}"#,
    ] {
        assert!(parse_sessions(output).unwrap().is_empty());
    }
}

#[test]
fn leading_recognized_log_lines_are_ignored() {
    let output = " \n[INFO] Loading {prices}\r\n[WARN] Cached\n[DEBUG] Sources\n[TRACE] Ready\n {\"session\":[{\"period\":\"one\"}]} \n";
    assert_eq!(
        json!(parse_sessions(output).unwrap()),
        json!([{"period":"one"}])
    );
}

#[test]
fn malformed_json_and_unrecognized_noise_are_errors() {
    for output in [
        "",
        "ERROR: unavailable",
        "ERROR: unavailable []",
        "[INFO] Loading\n",
        "[INFO] []",
        "[INFORMATION] Loading\n[]",
        "[ERROR] unavailable\n[]",
        "Loading\n[]",
        "[",
        "{\"session\":[]",
        "[] trailing",
        "[]\n[INFO] Done",
        "[] {}",
        "[NaN]",
        "[Infinity]",
    ] {
        let error = parse_sessions(output).unwrap_err();
        assert!(
            error.starts_with("invalid pricing JSON:"),
            "{output:?}: {error}"
        );
    }
}

#[test]
fn missing_or_wrong_shaped_session_lists_are_errors() {
    for output in [
        "null",
        "42",
        "true",
        "\"text\"",
        "{}",
        r#"{"totals":{}}"#,
        r#"{"session":42}"#,
        r#"{"sessions":null}"#,
        r#"{"data":{}}"#,
    ] {
        let error = parse_sessions(output).unwrap_err();
        assert!(
            error.starts_with("invalid pricing envelope:"),
            "{output}: {error}"
        );
    }
}

#[test]
fn competing_envelope_keys_are_errors_even_when_equal() {
    for output in [
        r#"{"session":[],"sessions":[]}"#,
        r#"{"sessions":[],"data":[{}]}"#,
        r#"{"session":null,"data":[]}"#,
    ] {
        assert_eq!(
            parse_sessions(output).unwrap_err(),
            "invalid pricing envelope: multiple session lists"
        );
    }
}

#[test]
fn non_object_entries_identify_their_position() {
    for entry in ["null", "[]", "42", "true", "\"text\""] {
        for output in [
            format!("[{{}},{entry}]"),
            format!("{{\"session\":[{{}},{entry}]}}"),
        ] {
            assert_eq!(
                parse_sessions(&output).unwrap_err(),
                "invalid pricing session at index 1: expected an object"
            );
        }
    }
}
