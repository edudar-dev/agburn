use std::ffi::OsString;
use std::io::{self, Write};
use std::process::ExitCode;

const HELP: &str = "agburn — Rust migration prototype

Usage: agburn --help | --version

Options:
  -h, --help  Show this help
  --version   Show the version

Session reporting is not available in this prototype. Use the installed Python agburn.
";

/// Return informational output or an actionable error for the prototype's arguments.
fn command_output(arguments: &[OsString]) -> Result<String, &'static str> {
    match arguments {
        [option] if option == "--help" || option == "-h" => Ok(HELP.to_owned()),
        [option] if option == "--version" => Ok(format!("agburn {}\n", env!("CARGO_PKG_VERSION"))),
        [] => Err("session reporting is not available in the Rust prototype; use --help"),
        _ => Err("unsupported arguments; use --help to see supported options"),
    }
}

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let result = command_output(&arguments)
        .map_err(str::to_owned)
        .and_then(|output| {
            io::stdout()
                .lock()
                .write_all(output.as_bytes())
                .map_err(|error| format!("could not write output: {error}"))
        });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            if writeln!(io::stderr().lock(), "agburn: {error}").is_err() {
                return ExitCode::FAILURE;
            }
            ExitCode::FAILURE
        }
    }
}
