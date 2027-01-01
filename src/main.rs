use agburn::aggregate::{Row, build_rows, select};
use agburn::metadata::{Agent, Metadata};
use agburn::pricing::command::{PricingCommand, session_command_for_agent};
use agburn::pricing::process::{PricingError, run_cancellable, run_sessions};
use agburn::pricing::session::{
    PricedSession, normalize_focused_sessions, normalize_unified_sessions,
};
use agburn::providers::{
    HostDirs, Scan, antigravity::scan_antigravity, claude::scan_claude, codex::scan_codex,
};
use agburn::render::{
    OutputFormat, render_csv, render_csv_by_model, render_json, render_json_by_model, render_jsonl,
    render_jsonl_by_model, render_pretty, render_pretty_by_model,
};
use agburn::timestamps::Timestamp;
use agburn::watch::{WatchConfig, run_watch};
use agburn::window::{WindowMode, cutoff_at, effective_limit, parse_since_date};
use chrono::{DateTime, Local};
use std::ffi::OsString;
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const PRICING_TIMEOUT_SECS: u64 = 120;
const DEFAULT_INTERVAL_SECS: u64 = 60;
const WATCH_POLL_MILLIS: u64 = 100;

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
  --by-model                  Break each session down by model
  -f, --format, --output FMT  Output format: pretty, csv, json, jsonl (default: pretty)
  -w, --watch                 Refresh continuously
                              Pretty terminal: 1 Explorer (default), 2 Dashboard, 3 Table
                              Right opens subagents in Explorer, Left returns to parent
                              m models in Table
                              Enter details, Esc back, s sort by updated or cost
                              Up/Down select, Page Up/Down page, r refresh, q or Ctrl+C quit
  -i, --interval N            Refresh interval in seconds (default: 60)
";

#[derive(Clone, Copy, PartialEq, Eq)]
enum AgentFilter {
    All,
    Claude,
    Codex,
    Antigravity,
}

#[derive(Clone, Copy)]
struct CliOptions {
    limit: Option<usize>,
    window: WindowMode,
    agent: AgentFilter,
    show_pct: bool,
    by_model: bool,
    format: OutputFormat,
    watch: bool,
    interval_secs: u64,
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

fn parse_interval(val: &str) -> Result<u64, CliError> {
    match val.parse::<u64>() {
        Ok(n) if n >= 1 => Ok(n),
        _ => Err(err2(format!(
            "invalid interval `{val}`; expected a positive integer"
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
        by_model: false,
        format: OutputFormat::Pretty,
        watch: false,
        interval_secs: DEFAULT_INTERVAL_SECS,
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
        } else if arg == "--by-model" {
            opts.by_model = true;
        } else if arg == "-f" || arg == "--format" || arg == "--output" {
            opts.format = parse_format(next_val(&args, &mut i, arg)?)?;
        } else if let Some(val) = arg
            .strip_prefix("--format=")
            .or_else(|| arg.strip_prefix("--output="))
        {
            opts.format = parse_format(val)?;
        } else if arg == "-w" || arg == "--watch" {
            opts.watch = true;
        } else if arg == "-i" || arg == "--interval" {
            opts.interval_secs = parse_interval(next_val(&args, &mut i, arg)?)?;
        } else if let Some(val) = arg.strip_prefix("--interval=") {
            opts.interval_secs = parse_interval(val)?;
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
    if opts.watch && opts.format == OutputFormat::Json {
        return Err(err2(
            "--watch with --format json is not a valid JSON stream; use jsonl or csv",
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

fn resolve_host_dirs() -> HostDirs {
    let dir = |var| {
        std::env::var_os(var)
            .filter(|val| !val.is_empty())
            .map(PathBuf::from)
    };
    HostDirs {
        xdg_config_home: dir("XDG_CONFIG_HOME"),
        app_data: dir("APPDATA"),
        orca_user_data: dir("ORCA_USER_DATA_PATH"),
        t3code_home: dir("T3CODE_HOME"),
    }
}

fn resolve_pricing_command(agent: Option<Agent>) -> Result<PricingCommand, String> {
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
    session_command_for_agent(override_str, &exe, agent)
}

fn run_report(
    opts: &CliOptions,
    now: DateTime<Local>,
    include_csv_header: bool,
) -> Result<String, String> {
    let collected = collect_sessions(opts, now, None)?;
    let rows = build_rows(&collected.sessions, &collected.metadata)?;
    let mut rows = select(rows, collected.cutoff, collected.limit);
    for row in &mut rows {
        row.link_launcher(&collected.metadata);
    }
    for warning in collected.warnings {
        let _ = writeln!(io::stderr().lock(), "agburn: warning: {warning}");
    }
    render_report(opts, &rows, now, include_csv_header)
}

struct Collected {
    sessions: Vec<PricedSession>,
    metadata: Metadata,
    cutoff: Option<Timestamp>,
    limit: Option<usize>,
    warnings: Vec<String>,
}

fn collect_sessions(
    opts: &CliOptions,
    now: DateTime<Local>,
    cancelled: Option<&std::sync::Arc<AtomicBool>>,
) -> Result<Collected, PricingError> {
    let cutoff = cutoff_at(&opts.window, now);
    let limit = effective_limit(opts.limit, &opts.window);
    let home = resolve_home()?;
    let selected_agent = match opts.agent {
        AgentFilter::All => None,
        AgentFilter::Claude => Some(Agent::Claude),
        AgentFilter::Codex => Some(Agent::Codex),
        AgentFilter::Antigravity => Some(Agent::Antigravity),
    };
    // The focused Codex report has no per-model cost; the unified one does.
    let report_agent = selected_agent.filter(|agent| !(opts.by_model && *agent == Agent::Codex));
    let cmd = resolve_pricing_command(report_agent)?;
    let timeout = Duration::from_secs(PRICING_TIMEOUT_SECS);
    let raw = match cancelled {
        Some(flag) => run_cancellable(&cmd, timeout, flag)?,
        None => run_sessions(&cmd, timeout)?,
    };
    let mut sessions = match report_agent {
        Some(agent) => normalize_focused_sessions(&raw, agent)?,
        None => normalize_unified_sessions(&raw)?,
    };
    sessions.retain(|session| selected_agent.is_none_or(|agent| session.key.agent == agent));
    let scan = Scan(cancelled);
    let mut meta = Metadata::default();
    let mut warnings = Vec::new();
    let needs_launchers =
        cancelled.is_some() || matches!(opts.format, OutputFormat::Json | OutputFormat::Jsonl);
    if needs_launchers && selected_agent.is_none() {
        scan_launchers(&home, cutoff, scan, &mut meta, &mut warnings)?;
    } else {
        if matches!(opts.agent, AgentFilter::All | AgentFilter::Claude) {
            warnings.extend(scan_claude(&home, cutoff, &mut meta, scan));
        }
        if matches!(opts.agent, AgentFilter::All | AgentFilter::Codex) {
            warnings.extend(scan_codex(&home, cutoff, &mut meta, scan));
        }
        if matches!(opts.agent, AgentFilter::All | AgentFilter::Antigravity) {
            let hosts = resolve_host_dirs();
            warnings.extend(scan_antigravity(&home, &hosts, cutoff, &mut meta, scan));
        }
    }
    if scan.cancelled() {
        return Err(PricingError::Report("metadata collection cancelled".into()));
    }
    Ok(Collected {
        sessions,
        metadata: meta,
        cutoff,
        limit,
        warnings,
    })
}

fn scan_launchers(
    home: &std::path::Path,
    cutoff: Option<Timestamp>,
    scan: Scan,
    meta: &mut Metadata,
    warnings: &mut Vec<String>,
) -> Result<(), String> {
    // Command discovery reads entire rollouts. Overlap it with the independent
    // agent scans so it does not add another full history pass to refresh time.
    let mut codex = Metadata::default();
    let mut antigravity = Metadata::default();
    let hosts = resolve_host_dirs();
    let temporary = std::env::temp_dir();
    meta.launches = Some(agburn::launch::Launches::new(
        home.to_path_buf(),
        temporary.clone(),
    ));
    codex.launches = Some(agburn::launch::Launches::new(
        home.to_path_buf(),
        temporary.clone(),
    ));
    antigravity.launches = Some(agburn::launch::Launches::new(home.to_path_buf(), temporary));
    std::thread::scope(|scope| {
        let codex_scan = std::thread::Builder::new()
            .spawn_scoped(scope, || scan_codex(home, cutoff, &mut codex, scan))
            .map_err(|err| format!("cannot start Codex scan: {err}"))?;
        let ag_scan = std::thread::Builder::new()
            .spawn_scoped(scope, || {
                scan_antigravity(home, &hosts, cutoff, &mut antigravity, scan)
            })
            .map_err(|err| format!("cannot start Antigravity scan: {err}"))?;
        warnings.extend(scan_claude(home, cutoff, meta, scan));
        warnings.extend(
            codex_scan
                .join()
                .map_err(|_| "Codex scan panicked".to_string())?,
        );
        warnings.extend(
            ag_scan
                .join()
                .map_err(|_| "Antigravity scan panicked".to_string())?,
        );
        Ok::<(), String>(())
    })?;
    meta.merge_agent(codex);
    meta.merge_agent(antigravity);
    Ok(())
}

fn render_report(
    opts: &CliOptions,
    rows: &[Row],
    now: DateTime<Local>,
    include_csv_header: bool,
) -> Result<String, String> {
    let display_offset = Some(*now.offset());
    match opts.format {
        OutputFormat::Pretty if opts.by_model => {
            Ok(render_pretty_by_model(rows, opts.show_pct, display_offset))
        }
        OutputFormat::Pretty => Ok(render_pretty(rows, opts.show_pct, display_offset)),
        OutputFormat::Csv if opts.by_model => Ok(render_csv_by_model(
            rows,
            opts.show_pct,
            display_offset,
            include_csv_header,
        )),
        OutputFormat::Json if opts.by_model => {
            render_json_by_model(rows, opts.show_pct, display_offset)
        }
        OutputFormat::Jsonl if opts.by_model => {
            render_jsonl_by_model(rows, opts.show_pct, display_offset)
        }
        OutputFormat::Csv => Ok(render_csv(
            rows,
            opts.show_pct,
            display_offset,
            include_csv_header,
        )),
        OutputFormat::Json => render_json(rows, opts.show_pct, display_offset),
        OutputFormat::Jsonl => render_jsonl(rows, opts.show_pct, display_offset),
    }
}

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
extern "C" fn handle_sigint(_sig: i32) {
    INTERRUPTED.store(true, Ordering::SeqCst);
}

#[cfg(unix)]
fn install_sigint_handler() {
    const SIGINT: i32 = 2;
    unsafe extern "C" {
        fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
    }
    // SAFETY: `handle_sigint` only performs an async-signal-safe atomic store.
    unsafe {
        signal(SIGINT, handle_sigint);
    }
}

#[cfg(not(unix))]
fn install_sigint_handler() {}

fn wait_next_interval(interval_secs: u64) -> bool {
    let poll_step = Duration::from_millis(WATCH_POLL_MILLIS);
    let deadline = Instant::now() + Duration::from_secs(interval_secs);
    while !INTERRUPTED.load(Ordering::SeqCst) {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return true;
        }
        std::thread::sleep(remaining.min(poll_step));
    }
    false
}

fn write_output(output: &str) -> ExitCode {
    match io::stdout().lock().write_all(output.as_bytes()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(err) => {
            let _ = writeln!(io::stderr().lock(), "agburn: could not write output: {err}");
            ExitCode::FAILURE
        }
    }
}

mod interactive;

fn main() -> ExitCode {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    let launched = Local::now();
    let action = match parse_args(&arguments, launched) {
        Ok(action) => action,
        Err(CliError(code, msg)) => {
            let _ = writeln!(io::stderr().lock(), "agburn: {msg}");
            return ExitCode::from(code);
        }
    };
    match action {
        CliAction::Help => write_output(HELP),
        CliAction::Version => write_output(&format!("agburn {}\n", env!("CARGO_PKG_VERSION"))),
        CliAction::Run(opts) if opts.watch => {
            INTERRUPTED.store(false, Ordering::SeqCst);
            install_sigint_handler();
            if opts.format == OutputFormat::Pretty
                && io::stdin().is_terminal()
                && io::stdout().is_terminal()
            {
                return match interactive::run(opts) {
                    Ok(()) => write_output("Stopped.\n"),
                    Err(error) => {
                        eprintln!("agburn: {error}");
                        ExitCode::FAILURE
                    }
                };
            }
            let config = WatchConfig {
                format: opts.format,
                show_pct: opts.show_pct,
                interval_secs: opts.interval_secs,
                is_tty: io::stdout().is_terminal(),
                now_anchored: matches!(opts.window, WindowMode::Now(_)),
                launched,
            };
            let mut out = io::stdout().lock();
            let mut err = io::stderr().lock();
            match run_watch(
                &config,
                Local::now,
                |now, include_header| run_report(&opts, now, include_header),
                wait_next_interval,
                &mut out,
                &mut err,
            ) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    let _ = writeln!(err, "agburn: could not write output: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        CliAction::Run(opts) => match run_report(&opts, launched, true) {
            Ok(output) => write_output(&output),
            Err(msg) => {
                let _ = writeln!(io::stderr().lock(), "agburn: {msg}");
                ExitCode::FAILURE
            }
        },
    }
}
