use std::ffi::OsStr;
use std::process::{Command, Output};

fn run(arguments: &[impl AsRef<OsStr>]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_agburn"))
        .args(arguments)
        .output()
        .expect("the built CLI should run")
}

#[test]
fn help_lists_supported_options() {
    for option in ["--help", "-h"] {
        let output = run(&[option]);
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(stdout.contains("Usage: agburn"));
        assert!(stdout.contains("--help"));
        assert!(stdout.contains("--version"));
        assert!(stdout.contains("prototype"));
    }
}

#[test]
fn version_reports_package_version() {
    let output = run(&["--version"]);
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    assert_eq!(output.stdout, b"agburn 0.1.0\n");
}

#[test]
fn unsupported_arguments_fail_with_help_guidance() {
    for arguments in [
        vec!["--unknown"],
        vec!["--help", "extra"],
        vec!["--version", "extra"],
    ] {
        let output = run(&arguments);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("unsupported arguments"));
        assert!(stderr.contains("--help"));
    }
}

#[test]
fn no_arguments_explains_reporting_is_unavailable() {
    let output = run(&[] as &[&str]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("not available"));
    assert!(stderr.contains("--help"));
}

#[cfg(unix)]
#[test]
fn non_utf8_argument_is_rejected_without_panicking() {
    use std::os::unix::ffi::OsStrExt;

    let output = run(&[OsStr::from_bytes(b"\xff")]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("unsupported arguments"));
    assert!(!stderr.contains("panicked"));
}
