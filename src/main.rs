use agburn::aggregate::{build_rows, select};
use agburn::metadata::{Agent, Metadata};
use agburn::pricing::command::{PricingCommand, session_command};
use agburn::pricing::process::run_sessions;
use agburn::pricing::session::normalize_unified_sessions;
use agburn::providers::{collect_antigravity, collect_claude, collect_codex};
use agburn::render::{render_csv, render_json, render_jsonl, render_pretty};
use agburn::window::{WindowMode, cutoff_at, effective_limit, parse_since_date};
use chrono::{DateTime, Local};
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

const PRICING_TIMEOUT_SECS: u64 = 120;

const HELP: &str = "\
agburn - Show cost and token usage per AI coding-agent session.

Usage: agburn [OPTIONS]

Options:
  -h, --help                  Show this help and exit
  --version                   Show version and exit
  -n, --limit N               Max sessions to show (default: 15, or all with a time window)
  --today                     Only sessions active today
  --since YYYY-MM-DD          Only sessions active since this date
  --now                       Only sessions active from launch onward
  -a, --agent AGENT           Filter by agent: all, claude, codex, antigravity (default: all)
  -p, --pct, --percent        Show share of displayed total (requires -a)
  -f, --format, --output FMT  Output format: pretty, csv, json, jsonl (default: pretty)
";

#[derive(Clone, Copy, PartialEq, Eq)]
enum AgentFilter {
    All,
    Claude,
    Codex,
    Antigravity,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OutputFormat {
    Pretty,
    Csv,
    Json,
    Jsonl,
}

struct CliOptions {
    limit: Option<usize>,
    window: WindowMode,
    agent: AgentFilter,
    show_pct: bool,
    format: OutputFormat,
}

enum CliAction {
    Help,
    Version,
    Run(CliOptions),
}

struct CliError(u8, String);

fn err2(msg: impl Into<String>) -> CliError {
    CliError(2, msg.into())
}

fn next_val<'a>(args: &'a [String], i: &mut usize, flag: &str) -> Result<&'a str, CliError> {
    *i += 1;
    args.get(*i)
        .map(String::as_str)
        .ok_or_else(|| err2(format!("option `{flag}` requires a value")))
}

fn parse_limit(val: &str) -> Result<usize, CliError> {
    match val.parse::<usize>() {
        Ok(n) if n >= 1 => Ok(n),
        _ => Err(err2(format!(
            "invalid limit `{val}`; expected a positive integer"
        ))),
    }
}

fn parse_agent(val: &str) -> Result<AgentFilter, CliError> {
    match val {
        "all" => Ok(AgentFilter::All),
        "claude" => Ok(AgentFilter::Claude),
        "codex" => Ok(AgentFilter::Codex),
        "antigravity" => Ok(AgentFilter::Antigravity),
        _ => Err(err2(format!(
            "invalid agent `{val}`; expected all, claude, codex, or antigravity"
        ))),
    }
}

fn parse_format(val: &str) -> Result<OutputFormat, CliError> {
    match val {
        "pretty" => Ok(OutputFormat::Pretty),
        "csv" => Ok(OutputFormat::Csv),
        "json" => Ok(OutputFormat::Json),
        "jsonl" => Ok(OutputFormat::Jsonl),
        _ => Err(err2(format!(
            "invalid format `{val}`; expected pretty, csv, json, or jsonl"
        ))),
    }
}

fn set_window(slot: &mut WindowMode, new_mode: WindowMode) -> Result<(), CliError> {
    if *slot != WindowMode::None {
        return Err(err2(
            "options `--today`, `--since`, and `--now` are mutually exclusive",
        ));
    }
    *slot = new_mode;
    Ok(())
}

/// Parse CLI arguments into an action or an exit-coded diagnostic.
fn parse_args(raw: &[OsString], launched: DateTime<Local>) -> Result<CliAction, CliError> {
    let args: Vec<String> = raw
        .iter()
        .map(|a| {
            a.to_str()
                .map(str::to_owned)
                .ok_or_else(|| err2("arguments must be valid UTF-8"))
        })
        .collect::<Result<_, _>>()?;
    if let [single] = args.as_slice() {
        if single == "-h" || single == "--help" {
            return Ok(CliAction::Help);
        }
        if single == "--version" {
            return Ok(CliAction::Version);
        }
    }
    let mut opts = CliOptions {
        limit: None,
        window: WindowMode::None,
        agent: AgentFilter::All,
        show_pct: false,
        format: OutputFormat::Pretty,
    };
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "-n" || arg == "--limit" {
            opts.limit = Some(parse_limit(next_val(&args, &mut i, arg)?)?);
        } else if let Some(val) = arg.strip_prefix("--limit=") {
            opts.limit = Some(parse_limit(val)?);
        } else if arg == "--today" {
            set_window(&mut opts.window, WindowMode::Today)?;
        } else if arg == "--since" {
            let ts = parse_since_date(next_val(&args, &mut i, arg)?).map_err(err2)?;
            set_window(&mut opts.window, WindowMode::Since(ts))?;
        } else if let Some(val) = arg.strip_prefix("--since=") {
            let ts = parse_since_date(val).map_err(err2)?;
            set_window(&mut opts.window, WindowMode::Since(ts))?;
        } else if arg == "--now" {
            set_window(&mut opts.window, WindowMode::Now(launched.fixed_offset()))?;
        } else if arg == "-a" || arg == "--agent" {
            opts.agent = parse_agent(next_val(&args, &mut i, arg)?)?;
        } else if let Some(val) = arg.strip_prefix("--agent=") {
            opts.agent = parse_agent(val)?;
        } else if arg == "-p" || arg == "--pct" || arg == "--percent" {
            opts.show_pct = true;
        } else if arg == "-f" || arg == "--format" || arg == "--output" {
            opts.format = parse_format(next_val(&args, &mut i, arg)?)?;
        } else if let Some(val) = arg
            .strip_prefix("--format=")
            .or_else(|| arg.strip_prefix("--output="))
        {
            opts.format = parse_format(val)?;
        } else if arg == "-h" || arg == "--help" || arg == "--version" {
            return Err(err2(format!("unexpected arguments with `{arg}`")));
        } else if arg.starts_with('-') {
            return Err(err2(format!(
                "unknown option `{arg}`; use --help to see supported options"
            )));
        } else {
            return Err(err2(format!(
                "unexpected argument `{arg}`; use --help to see supported options"
            )));
        }
        i += 1;
    }
    if opts.show_pct && opts.agent == AgentFilter::All {
        return Err(err2(
            "--pct requires filtering to a specific agent (e.g. -a claude)",
        ));
    }
    Ok(CliAction::Run(opts))
}

fn resolve_home() -> Result<PathBuf, String> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    match std::env::var_os(var) {
        Some(val) if !val.is_empty() => Ok(PathBuf::from(val)),
        _ => Err(format!("{var} is not set or empty")),
    }
}

fn resolve_pricing_command() -> Result<PricingCommand, String> {
    let override_os = std::env::var_os("AGBURN_CCUSAGE");
    let override_str = match override_os.as_ref() {
        Some(val) => Some(
            val.to_str()
                .ok_or_else(|| "AGBURN_CCUSAGE is not valid UTF-8".to_owned())?,
        ),
        None => None,
    };
    let exe = if override_str.is_some() {
        PathBuf::new()
    } else {
        std::env::current_exe()
            .map_err(|err| format!("cannot locate agburn executable: {err}; set AGBURN_CCUSAGE"))?
    };
    session_command(override_str, &exe)
}

fn run_report(opts: &CliOptions, launched: DateTime<Local>) -> Result<String, String> {
    let cutoff = cutoff_at(&opts.window, launched);
    let limit = effective_limit(opts.limit, &opts.window);
    let display_offset = Some(*launched.offset());
    let home = resolve_home()?;
    let cmd = resolve_pricing_command()?;
    let raw = run_sessions(&cmd, Duration::from_secs(PRICING_TIMEOUT_SECS))?;
    let mut sessions = normalize_unified_sessions(&raw)?;
    match opts.agent {
        AgentFilter::Claude => sessions.retain(|s| s.key.agent == Agent::Claude),
        AgentFilter::Codex => sessions.retain(|s| s.key.agent == Agent::Codex),
        AgentFilter::Antigravity => sessions.retain(|s| s.key.agent == Agent::Antigravity),
        AgentFilter::All => {}
    }
    let mut meta = Metadata::default();
    let mut warnings = Vec::new();
    if matches!(opts.agent, AgentFilter::All | AgentFilter::Claude) {
        warnings.extend(collect_claude(&home, cutoff, &mut meta));
    }
    if matches!(opts.agent, AgentFilter::All | AgentFilter::Codex) {
        warnings.extend(collect_codex(&home, cutoff, &mut meta));
    }
    if matches!(opts.agent, AgentFilter::All | AgentFilter::Antigravity) {
        warnings.extend(collect_antigravity(&home, cutoff, &mut meta));
    }
    for warning in warnings {
        let _ = writeln!(io::stderr().lock(), "agburn: warning: {warning}");
    }
    let rows = select(build_rows(&sessions, &meta)?, cutoff, limit);
    match opts.format {
        OutputFormat::Pretty => Ok(render_pretty(&rows, opts.show_pct, display_offset)),
        OutputFormat::Csv => Ok(render_csv(&rows, opts.show_pct, display_offset, true)),
        OutputFormat::Json => render_json(&rows, opts.show_pct, display_offset),
        OutputFormat::Jsonl => render_jsonl(&rows, opts.show_pct, display_offset),
    }
}

fn execute(arguments: &[OsString]) -> Result<String, CliError> {
    let launched = Local::now();
    match parse_args(arguments, launched)? {
        CliAction::Help => Ok(HELP.to_owned()),
        CliAction::Version => Ok(format!("agburn {}\n", env!("CARGO_PKG_VERSION"))),
        CliAction::Run(opts) => run_report(&opts, launched).map_err(|msg| CliError(1, msg)),
    }
}

fn main() -> ExitCode {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    match execute(&arguments) {
        Ok(output) => match io::stdout().lock().write_all(output.as_bytes()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) if err.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
            Err(err) => {
                let _ = writeln!(io::stderr().lock(), "agburn: could not write output: {err}");
                ExitCode::FAILURE
            }
        },
        Err(CliError(code, msg)) => {
            let _ = writeln!(io::stderr().lock(), "agburn: {msg}");
            ExitCode::from(code)
        }
    }
}
