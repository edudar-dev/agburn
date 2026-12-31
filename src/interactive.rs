mod dashboard;
mod style;
use super::{CliOptions, INTERRUPTED, PricingError, collect_sessions};
use agburn::{
    aggregate::{Row, Subagents, WatchReport, sort_by_updated, watch_report},
    metadata::SessionKey,
    render::{
        Inspector, Placement, TableLayout, WatchList, WatchOrder, agent_name, clip, report_list,
        subagent_header,
    },
};
use chrono::{DateTime, Local};
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
    style::{Print, ResetColor},
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use dashboard::Summary;
use std::{
    io::{self, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use style::Theme;

use unicode_width::UnicodeWidthStr;

const SIDE_BY_SIDE: usize = 120;
const LIST_PERCENT: usize = 68;
const PERCENT: usize = 100;
const DIVIDER: &str = " │ ";
const HEADER_LINES: usize = 2;
const STATE_COLUMNS: usize = 13;
const STATUS_LINES: usize = 1;
const FULL_HEADER_HEIGHT: usize = 9;
const INPUT_POLL: Duration = Duration::from_millis(50);
const FRAME_INTERVAL: Duration = Duration::from_millis(150);
const REFRESH_LABEL: &str = "Refreshing ";
const FRAMES: [char; 4] = ['|', '/', '-', '\\'];

type Snapshot = (WatchReport, Summary, Vec<String>);
type Report = Result<Snapshot, PricingError>;
type DisplayReport = Result<Snapshot, String>;

struct Refresh {
    cancelled: Arc<AtomicBool>,
    worker: JoinHandle<Report>,
}

impl Refresh {
    fn start(mut opts: CliOptions, now: DateTime<Local>) -> io::Result<Self> {
        // Codex needs unified pricing even when the initial view hides models.
        opts.by_model = true;
        let cancelled = Arc::new(AtomicBool::new(false));
        let request = cancelled.clone();
        let worker = thread::Builder::new().spawn(move || {
            let collected = collect_sessions(&opts, now, Some(&request))?;
            let report = watch_report(
                &collected.sessions,
                &collected.metadata,
                collected.cutoff,
                collected.limit,
            )?;
            let summary = Summary::new(&report.rows, collected.cutoff, collected.limit)?;
            Ok((report, summary, collected.warnings))
        })?;
        Ok(Self { cancelled, worker })
    }

    fn finish(self) -> io::Result<DisplayReport> {
        match self
            .worker
            .join()
            .map_err(|_| io::Error::other("refresh worker panicked"))?
        {
            Err(PricingError::Cleanup(error)) => Err(io::Error::other(error)),
            report => Ok(report.map_err(String::from)),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Explorer,
    Dashboard,
    Table,
}

struct Roots {
    rows: Vec<Row>,
    selected: usize,
    top: usize,
    order: WatchOrder,
}

fn sort_for_display(rows: &mut [Row], order: WatchOrder) {
    if order == WatchOrder::Total {
        rows.sort_by(|a, b| b.total_cost().total_cmp(&a.total_cost()));
    }
}

/// Follow a full session key, falling back to its nearest surviving position.
fn selection(old: &[Row], selected: usize, rows: &[Row]) -> usize {
    old.get(selected)
        .and_then(|row| rows.iter().position(|next| next.key == row.key))
        .unwrap_or_else(|| selected.min(rows.len().saturating_sub(1)))
}

struct View {
    theme: Theme,
    screen: Screen,
    details: Option<usize>,
    detail_page: usize,
    rows: Vec<Row>,
    summary: Summary,
    subagents: Subagents,
    roots: Option<Roots>,
    by_model: bool,
    order: WatchOrder,
    top: usize,
    page: usize,
    selected: usize,
    starts: Vec<usize>,
    body_len: usize,
    skipped_models: usize,
    message: String,
    refreshed: Option<DateTime<Local>>,
}

enum Action {
    Quit,
    Refresh,
    Redraw,
    Ignore,
}

/// Reserve the same report columns for the wordmark, spinner, tabs and clock.
fn report_banner(state: &str, tabs: &str, clock: &str, width: usize) -> String {
    // The approved layout gives the wordmark and animation the same 13-cell slot.
    let left = format!("{state:STATE_COLUMNS$}  {tabs}");
    if !clock.is_empty() && left.width() + clock.width() + 2 <= width {
        return aligned(&left, clock.trim_start(), width);
    }
    if let Some(time) = clock.split_whitespace().next_back()
        && left.width() + time.width() + 2 <= width
    {
        return aligned(&left, time, width);
    }
    left
}

fn aligned(left: &str, right: &str, width: usize) -> String {
    let left = clip(left, width.saturating_sub(right.width() + 1));
    let gap = width.saturating_sub(left.width() + right.width());
    format!("{left}{}{right}", " ".repeat(gap))
}

impl View {
    fn report_space(&self, height: usize) -> (usize, bool) {
        let remaining = height.saturating_sub(STATUS_LINES + usize::from(!self.message.is_empty()));
        // Keep the sole remaining row for the selected subagent.
        let show_parent = self.roots.is_some() && remaining > 1;
        (remaining - usize::from(show_parent), show_parent)
    }

    fn contributions(&self, root: &SessionKey) -> Option<Vec<Row>> {
        let mut rows: Vec<_> = self.subagents.get(root)?.values().cloned().collect();
        sort_by_updated(&mut rows);
        Some(rows)
    }

    /// Open the selected root's individual contributions from the cached report.
    fn open_subagents(&mut self) {
        let Some(row) = self.rows.get(self.selected) else {
            return;
        };
        let Some(rows) = self.contributions(&row.key) else {
            return;
        };
        self.roots = Some(Roots {
            rows: std::mem::replace(&mut self.rows, rows),
            selected: self.selected,
            top: self.top,
            order: self.order,
        });
        self.selected = 0;
        self.top = 0;
        self.order = WatchOrder::Updated;
    }

    fn return_to_roots(&mut self) {
        if let Some(roots) = self.roots.take() {
            self.rows = roots.rows;
            self.selected = roots.selected;
            self.top = roots.top;
            self.order = roots.order;
            self.details = None;
        }
    }

    /// Describe the visible body lines, including a pinned session above skipped models.
    fn position(&self) -> String {
        let total = self.body_len;
        if self.rows.is_empty() || self.page == 0 {
            return String::new();
        }
        let first = self.top + 1;
        let skipped = if self.page > 1 {
            self.skipped_models
        } else {
            0
        };
        let last = (self.top + self.page + skipped).min(total);
        let (mut visible, start) = if skipped > 0 {
            let model = first + skipped + 1;
            (format!("{first} + {model}"), model)
        } else {
            (first.to_string(), first)
        };
        if last > start {
            visible.push_str(&format!("–{last}"));
        }
        let boundary = match (first == 1 && skipped == 0, last == total) {
            (true, true) => " all",
            (true, false) => " top",
            (false, true) => " end",
            (false, false) => "",
        };
        format!(" | {visible} of {total}{boundary}")
    }

    fn replace(&mut self, mut rows: Vec<Row>) {
        sort_for_display(&mut rows, self.order);
        self.selected = selection(&self.rows, self.selected, &rows);
        self.skipped_models = 0;
        self.rows = rows;
        if self.rows.is_empty() {
            self.details = None;
        }
    }

    fn move_cursor(&mut self, key: KeyCode) {
        let Some(&start) = self.starts.get(self.selected) else {
            return;
        };
        let last = self.starts.len() - 1;
        let end = self
            .starts
            .get(self.selected + 1)
            .copied()
            .unwrap_or(self.body_len);
        let page = self.page.max(1);
        // Repeat the selected session above each page of an oversized breakdown.
        let step = page.saturating_sub(1);
        let max_skip = (end - start).saturating_sub(page);
        if key == KeyCode::PageDown && step > 0 && self.skipped_models < max_skip {
            self.skipped_models = (self.skipped_models + step).min(max_skip);
            return;
        }
        if key == KeyCode::PageDown && self.selected == last {
            return;
        }
        if key == KeyCode::PageUp && self.skipped_models > 0 {
            self.skipped_models = self.skipped_models.saturating_sub(step);
            return;
        }
        let previous_skip = self.skipped_models;
        self.skipped_models = 0;
        self.selected = match key {
            KeyCode::Up => self.selected.saturating_sub(1),
            KeyCode::Down => (self.selected + 1).min(last),
            KeyCode::PageUp => {
                let previous_top = self.top;
                self.top = previous_top.saturating_sub(page);
                let target = start.saturating_sub(page);
                let index = self.starts.partition_point(|&line| line <= target) - 1;
                // Pinning a group above the page can hide sessions between pages.
                if self.starts[index] < self.top
                    && self
                        .starts
                        .get(index + 1)
                        .is_some_and(|&next| next < previous_top)
                {
                    self.selected = index + 1;
                    return;
                }
                self.skipped_models = target.saturating_sub(self.starts[index]);
                index
            }
            KeyCode::PageDown => {
                let target = start + previous_skip + page;
                let mut index = self.starts.partition_point(|&line| line <= target) - 1;
                self.top += page + previous_skip;
                // A tall target can push earlier unseen sessions off the page.
                let end = self.starts.get(index + 1).copied().unwrap_or(self.body_len);
                if end > self.top + page {
                    index = self.starts.partition_point(|&line| line <= self.top) - 1;
                }
                // Only skip model lines already visible on the previous page.
                self.skipped_models = self.top.saturating_sub(self.starts[index] + 1);
                index
            }
            _ => self.selected,
        };
    }

    fn key(&mut self, key: KeyEvent) -> Action {
        if key.kind == KeyEventKind::Release {
            return Action::Ignore;
        }
        if let Some(scroll) = &mut self.details {
            match key.code {
                KeyCode::Left | KeyCode::Esc | KeyCode::Enter => self.details = None,
                KeyCode::Up => *scroll = scroll.saturating_sub(1),
                KeyCode::Down => *scroll += 1,
                KeyCode::PageUp => *scroll = scroll.saturating_sub(self.detail_page),
                KeyCode::PageDown => *scroll += self.detail_page,
                KeyCode::Char('1'..='3') => self.details = None,
                _ => {}
            }
            if !matches!(key.code, KeyCode::Char(_)) {
                return Action::Redraw;
            }
        }
        match key.code {
            KeyCode::Right if self.screen == Screen::Explorer && self.roots.is_none() => {
                self.open_subagents();
                Action::Redraw
            }
            KeyCode::Esc | KeyCode::Left if self.roots.is_some() => {
                self.return_to_roots();
                Action::Redraw
            }
            KeyCode::Enter if !self.rows.is_empty() => {
                self.details = Some(0);
                Action::Redraw
            }
            KeyCode::Char('q') => Action::Quit,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => Action::Quit,
            KeyCode::Char('r') => Action::Refresh,
            KeyCode::Char('s') => {
                self.order = match self.order {
                    WatchOrder::Updated => WatchOrder::Total,
                    WatchOrder::Total => WatchOrder::Updated,
                };
                let mut rows = self.rows.clone();
                if self.order == WatchOrder::Updated {
                    sort_by_updated(&mut rows);
                }
                self.replace(rows);
                Action::Redraw
            }
            KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown => {
                self.move_cursor(key.code);
                Action::Redraw
            }
            KeyCode::Char(key @ '1'..='3') => {
                self.return_to_roots();
                self.screen = match key {
                    '1' => Screen::Explorer,
                    '2' => Screen::Dashboard,
                    _ => Screen::Table,
                };
                self.skipped_models = 0;
                self.top = 0;
                Action::Redraw
            }
            KeyCode::Char('m') if self.screen == Screen::Table => {
                self.by_model = !self.by_model;
                self.skipped_models = 0;
                Action::Redraw
            }
            _ => Action::Ignore,
        }
    }

    /// Reconcile the saved parent before selecting a subagent from the new report.
    fn replace_report(&mut self, mut report: WatchReport) {
        self.subagents = report.subagents;
        let Some(roots) = &mut self.roots else {
            self.replace(report.rows);
            return;
        };
        let parent = roots.rows[roots.selected].key.clone();
        sort_for_display(&mut report.rows, roots.order);
        roots.selected = selection(&roots.rows, roots.selected, &report.rows);
        roots.rows = report.rows;
        if let Some(rows) = self.contributions(&parent) {
            self.replace(rows);
        } else {
            self.return_to_roots();
        }
    }

    fn update(&mut self, report: DisplayReport, now: DateTime<Local>) {
        match report {
            Ok((report, summary, warnings)) => {
                self.summary = summary;
                self.replace_report(report);
                self.refreshed = Some(now);
                self.message = warnings.join(" | ");
            }
            Err(error) => {
                // Put the diagnostic before the executable path on narrow terminals.
                let detail = error
                    .strip_prefix("pricing command ")
                    .and_then(|text| text.split_once("): "))
                    .map_or(error.as_str(), |(_, detail)| detail);
                self.message = format!("Error: {detail}");
            }
        }
    }

    fn frame(&mut self, opts: &CliOptions, indicator: Option<char>, size: (u16, u16)) -> String {
        let (width, height) = (usize::from(size.0), usize::from(size.1));
        let message = self.message.replace(char::is_control, " ");
        let notice =
            (!message.is_empty()).then(|| self.theme.banner(clip(&message, width), &message));
        let (available, show_parent) = self.report_space(height);
        let status = match (indicator, self.refreshed) {
            (Some(cell), Some(last)) => {
                format!("{REFRESH_LABEL}{cell} {}", last.format("%H:%M:%S %Z"))
            }
            (Some(cell), None) => format!("{REFRESH_LABEL}{cell}"),
            (None, Some(last)) => last.format("%H:%M:%S %Z").to_string(),
            (None, None) => "Failed".to_owned(),
        };
        let selected = self.refreshed.zip(self.rows.get(self.selected));
        let parent = self.roots.as_ref().map(|roots| &roots.rows[roots.selected]);
        let parent_header = parent
            .filter(|_| show_parent)
            .map(|root| self.theme.banner(&subagent_header(root, width), ""));
        if let Some(scroll) = &mut self.details
            && let Some((last, row)) = selected
        {
            let details = Inspector {
                row,
                offset: *last.offset(),
                width,
                parent,
            }
            .full(self.theme.details(agent_name(row.key.agent)));
            *scroll = (*scroll).min(details.len().saturating_sub(available));
            self.detail_page = available;
            let banner = format!("{status} | agburn Details | Esc Back | ↑↓ PgUp/Dn | q Quit");
            let banner = self.theme.banner(clip(&banner, width), &status);
            return std::iter::once(banner)
                .chain(notice)
                .chain(parent_header)
                .chain(details.into_iter().skip(*scroll))
                .take(height)
                .collect::<Vec<_>>()
                .join("\r\n");
        }
        let explorer = self.screen == Screen::Explorer;
        let full = available >= FULL_HEADER_HEIGHT;
        let available = available.saturating_sub(if full { 3 } else { 0 });
        let side = explorer && selected.is_some() && width >= SIDE_BY_SIDE;
        let list_width = if side {
            (width - DIVIDER.width()) * LIST_PERCENT / PERCENT
        } else {
            width
        };
        let mut inspector = match selected {
            Some((last, row)) if explorer => Inspector {
                row,
                offset: *last.offset(),
                width: if side {
                    width - list_width - DIVIDER.width()
                } else {
                    width
                },
                parent,
            }
            .styled_preview(
                if side {
                    available
                } else {
                    const MIN_PAGE: usize = 2;
                    available.saturating_sub(1 + MIN_PAGE)
                },
                if side {
                    Placement::Beside
                } else {
                    Placement::Below
                },
                self.theme.inspector(agent_name(row.key.agent)),
            ),
            _ => Vec::new(),
        };
        if side {
            let pane = width - list_width - DIVIDER.width();
            inspector.resize(available, self.theme.banner(&" ".repeat(pane), ""));
        }
        let below = if full && !side && available > inspector.len() + 1 {
            inspector.len()
        } else {
            0
        };
        let summary = if self.screen == Screen::Dashboard && self.refreshed.is_some() {
            let label = if full {
                "  Spend by agent".to_owned()
            } else {
                self.summary.compact_headline()
            };
            self.summary
                .lines(self.theme, width, available.saturating_sub(1), &label)
        } else {
            Vec::new()
        };
        let available = available - below - summary.len();
        // On short terminals give the separator's line to the selected session.
        let expanded = self.screen == Screen::Table && self.by_model;
        let headers = if self.refreshed.is_none() && indicator.is_some() {
            HEADER_LINES.min(available)
        } else if (explorer && full)
            || (self.screen == Screen::Dashboard && self.refreshed.is_some())
        {
            usize::from(available >= HEADER_LINES)
        } else if available < HEADER_LINES {
            0
        } else if available <= HEADER_LINES + usize::from(expanded) {
            1
        } else {
            HEADER_LINES
        };
        self.page = available.saturating_sub(headers);
        let models = if self.by_model {
            "MODEL on"
        } else {
            "MODEL off"
        };
        let mut table = match self.refreshed {
            Some(last) if self.screen != Screen::Table => report_list(
                &self.rows,
                last.fixed_offset(),
                self.order,
                list_width.saturating_sub(2),
                parent,
            ),
            Some(last) => {
                let layout = TableLayout {
                    width: list_width.saturating_sub(2),
                    show_pct: opts.show_pct,
                };
                let offset = *last.offset();
                if expanded {
                    layout.models(&self.rows, offset, self.order)
                } else {
                    layout.sessions(&self.rows, offset, self.order)
                }
            }
            None if indicator.is_some() => WatchList {
                text: "Loading first report…\nCollecting usage and session details".to_owned(),
                ..WatchList::default()
            },
            None => WatchList::default(),
        };
        self.starts = std::mem::take(&mut table.starts);
        let mut lines = table.text.lines();
        let header = lines.by_ref().take(HEADER_LINES).collect::<Vec<_>>();
        self.body_len = lines.clone().count();
        let selected = self.starts.get(self.selected).copied();
        let cursor = selected.unwrap_or(0);
        let end = self
            .starts
            .get(self.selected + 1)
            .copied()
            .unwrap_or(self.body_len);
        self.skipped_models = self
            .skipped_models
            .min((end - cursor).saturating_sub(self.page));
        self.top = self
            .top
            .min(self.body_len.saturating_sub(self.page))
            .clamp(end.saturating_sub(self.page).min(cursor), cursor);
        if self.skipped_models > 0 {
            self.top = cursor;
        }
        let position = self.position();
        let action = if parent.is_some() {
            " | ←/Esc Back"
        } else if self.screen == Screen::Explorer
            && self
                .rows
                .get(self.selected)
                .is_some_and(|row| row.subagents > 0)
        {
            " | → Subagents"
        } else {
            ""
        };
        let (view, active) = match self.screen {
            Screen::Explorer => ("Explorer", "1 Explorer"),
            Screen::Dashboard => ("Dashboard", "2 Dashboard"),
            Screen::Table => ("Table", "3 Table"),
        };
        let model = if self.screen == Screen::Table {
            format!("m {models}")
        } else {
            String::new()
        };
        let maximum = self.rows.iter().map(Row::total_cost).fold(0.0, f64::max);
        let body = lines
            .enumerate()
            .skip(self.top)
            .filter(|(index, _)| *index <= cursor || *index > cursor + self.skipped_models)
            .map(|(index, line)| {
                let marker = if Some(index) == selected { "> " } else { "  " };
                let line = format!("{marker}{line}");
                let line = clip(&line, list_width);
                let group = self.starts.partition_point(|&start| start <= index);
                let Some(row) = group.checked_sub(1).and_then(|i| self.rows.get(i)) else {
                    return self.theme.banner(line, "");
                };
                let offset = index - self.starts[group - 1];
                let cost = if offset == 0 {
                    row.total_cost()
                } else {
                    row.models()
                        .get(offset - 1)
                        .and_then(|m| m.known_cost())
                        .unwrap_or(0.0)
                };
                let share = if maximum > 0.0 { cost / maximum } else { 0.0 };
                self.theme
                    .session(line, &table, agent_name(row.key.agent), share)
            });
        let mut list = header
            .into_iter()
            .take(headers)
            .map(|line| {
                let line = if self.refreshed.is_some() {
                    format!("  {line}")
                } else {
                    line.to_owned()
                };
                let line = clip(&line, list_width);
                if table.numbers.is_some() {
                    self.theme.report_header(line)
                } else {
                    self.theme.banner(line, "")
                }
            })
            .chain(body)
            .take(available)
            .collect::<Vec<_>>();
        if full || explorer {
            list.resize(available, self.theme.empty_list_row(list_width));
        }
        if side {
            let divider = self.theme.divider();
            for (line, detail) in list.iter_mut().zip(&inspector) {
                line.push_str(&divider);
                line.push_str(detail);
            }
        } else {
            list.extend(inspector.into_iter().take(below));
        }
        let tab = self.theme.active_tab(active);
        let mut header = Vec::new();
        let banner = if self.refreshed.is_none() && indicator.is_none() {
            self.theme.banner(
                clip(&format!("Failed  r Retry  q Quit  {tab}"), width),
                "Failed",
            )
        } else {
            let state = match indicator {
                Some(cell) => format!("{REFRESH_LABEL}{cell}"),
                None => "agburn".to_owned(),
            };
            let clock = self.refreshed.map_or_else(String::new, |last| {
                // Reserve the full "Last" label even when idle.
                let label = if indicator.is_some() { "Last" } else { "●" };
                format!("{label:>4} {}", last.format("%H:%M:%S"))
            });
            let tabs = ["1 Explorer", "2 Dashboard", "3 Table"]
                .map(|name| if name == active { tab.as_str() } else { name })
                .join("  ");
            let compact = format!("{view}{position}{action} {model}");
            let hints = format!("{compact}  1/2/3 Enter s ↑↓ r q Quit");
            let labels = if full {
                &tabs
            } else if hints.width() + clock.width() + STATE_COLUMNS + 4 <= width {
                &hints
            } else {
                &compact
            };
            let mut banner = report_banner(&state, labels, &clock, width);
            if full && banner.width() > width {
                banner = report_banner(&state, &tab, &clock, width);
            }
            if full && self.refreshed.is_some() {
                let scope = self.summary.scope(&opts.window);
                let range = position.trim_start_matches(" | ");
                let legend = "  ● updated within 5m";
                let label = if self.screen != Screen::Table
                    && width >= 80
                    && scope.width() + legend.width() + range.width() + 2 <= width
                {
                    format!("{scope}{legend}")
                } else {
                    scope
                };
                let line = aligned(&label, range, width);
                header.push(self.theme.summary(&line));
                header.push(self.summary.strip(self.theme, width));
                let navigation = if parent.is_some() {
                    "Esc Parent"
                } else if action.is_empty() {
                    &model
                } else {
                    "→ Subagents"
                };
                let navigation = if navigation.is_empty() {
                    String::new()
                } else {
                    format!("{navigation}  ")
                };
                let refresh = if indicator.is_some() {
                    ""
                } else {
                    "r Refresh  "
                };
                let keys =
                    format!("↑ Prev  ↓ Next  Enter Details  {navigation}s Sort  {refresh}q Quit");
                let compact = format!("↑↓  Enter Details  {navigation}s Sort  {refresh}q Quit");
                let retry = if indicator.is_some() { "" } else { "r " };
                let minimal = format!("↑↓ Enter {navigation}s {retry}q Quit");
                let keys = if keys.width() <= width {
                    &keys
                } else if compact.width() <= width {
                    &compact
                } else {
                    &minimal
                };
                list.resize(available + below, String::new());
                list.push(self.theme.actions(clip(keys, width), width));
            }
            if full && self.refreshed.is_none() && !model.is_empty() {
                list.push(self.theme.banner(clip(&model, width), ""));
            }
            if full {
                self.theme.tabs(clip(&banner, width), &state, active)
            } else {
                self.theme.banner(clip(&banner, width), &state)
            }
        };
        std::iter::once(banner)
            .chain(header)
            .chain(notice)
            .chain(parent_header)
            .chain(summary)
            .chain(list)
            .take(height)
            .collect::<Vec<_>>()
            .join("\r\n")
    }

    fn draw(&mut self, opts: &CliOptions, indicator: Option<char>) -> io::Result<()> {
        let frame = self.frame(opts, indicator, terminal::size()?);
        let mut out = io::stdout().lock();
        let background = self.theme.background();
        execute!(out, Print(background), MoveTo(0, 0), Clear(ClearType::All))?;
        out.write_all(frame.as_bytes())?;
        out.flush()
    }
}

/// Update just the indicator, leaving the viewport and table untouched.
fn draw_indicator(view: &View, cell: char) -> io::Result<()> {
    let column = REFRESH_LABEL.len() as u16;
    let (width, height) = terminal::size()?;
    if width > column && height > 0 {
        let cell = cell.to_string();
        let indicator = if view.details.is_none()
            && view.report_space(usize::from(height)).0 >= FULL_HEADER_HEIGHT
        {
            format!("{}\x1b[0m", view.theme.status(&cell))
        } else {
            view.theme.banner(&cell, &cell)
        };
        execute!(io::stdout(), MoveTo(column, 0), Print(indicator))?;
    }
    Ok(())
}

pub(super) fn run(opts: CliOptions) -> io::Result<()> {
    with_terminal(|| watch(opts))
}

fn with_terminal(run: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    terminal::enable_raw_mode()?;
    let result = execute!(io::stdout(), EnterAlternateScreen, Hide).and_then(|()| run());
    let reset = execute!(io::stdout(), ResetColor);
    let screen = execute!(io::stdout(), Show, LeaveAlternateScreen);
    let mode = terminal::disable_raw_mode();
    result.and(reset).and(screen).and(mode)
}

enum Collection {
    Due,
    Running(Refresh, Instant),
    Waiting(Instant),
}

impl Collection {
    /// Return the indicator cell for the current refresh, if any.
    fn indicator(&self, now: Instant) -> Option<char> {
        let Self::Running(_, start) = self else {
            return None;
        };
        let frame = now.duration_since(*start).as_millis() / FRAME_INTERVAL.as_millis();
        Some(FRAMES[(frame % FRAMES.len() as u128) as usize])
    }

    fn request(&mut self) {
        if matches!(self, Self::Waiting(_)) {
            *self = Self::Due;
        }
    }

    fn due(&self, now: Instant, interval: Duration) -> bool {
        match self {
            Self::Due => true,
            Self::Waiting(last) => now.duration_since(*last) >= interval,
            Self::Running(..) => false,
        }
    }

    fn finish(&mut self, now: Instant) -> io::Result<DisplayReport> {
        let Self::Running(active, _) = std::mem::replace(self, Self::Waiting(now)) else {
            return Err(io::Error::other("no active refresh"));
        };
        active.finish()
    }
}

fn watch(opts: CliOptions) -> io::Result<()> {
    let mut view = View {
        theme: Theme::terminal(),
        screen: Screen::Explorer,
        details: None,
        detail_page: 0,
        rows: Vec::new(),
        summary: Summary::default(),
        subagents: Subagents::new(),
        roots: None,
        by_model: opts.by_model,
        order: WatchOrder::Updated,
        top: 0,
        page: 0,
        selected: 0,
        starts: Vec::new(),
        body_len: 0,
        skipped_models: 0,
        message: String::new(),
        refreshed: None,
    };
    let mut collection = Collection::Due;
    let result = event_loop(opts, &mut view, &mut collection, Instant::now);
    if let Collection::Running(active, _) = collection {
        active.cancelled.store(true, Ordering::Release);
        // The view is closing, so only cleanup failure matters here.
        let _ = active.finish()?;
    }
    result
}

fn event_loop(
    opts: CliOptions,
    view: &mut View,
    collection: &mut Collection,
    clock: impl Fn() -> Instant,
) -> io::Result<()> {
    let interval = Duration::from_secs(opts.interval_secs);
    let mut redraw = false;
    let mut previous = None;
    while !INTERRUPTED.load(Ordering::Acquire) {
        let now = clock();
        if matches!(collection, Collection::Running(active, _) if active.worker.is_finished()) {
            view.update(collection.finish(now)?, Local::now());
            redraw = true;
        }
        if collection.due(now, interval) {
            *collection = Collection::Running(Refresh::start(opts, Local::now())?, now);
            // Keep the notice row with a cached table so retrying cannot shift the viewport.
            if view.refreshed.is_none() {
                view.message.clear();
            }
            redraw = true;
        }
        let indicator = collection.indicator(now);
        if redraw {
            view.draw(&opts, indicator)?;
            redraw = false;
        } else if let Some(cell) = indicator
            && indicator != previous
        {
            draw_indicator(view, cell)?;
        }
        previous = indicator;
        if event::poll(INPUT_POLL)? {
            let action = match event::read()? {
                Event::Key(key) => view.key(key),
                Event::Resize(..) => Action::Redraw,
                _ => Action::Ignore,
            };
            match action {
                Action::Quit => break,
                Action::Refresh => collection.request(),
                Action::Redraw => redraw = true,
                Action::Ignore => {}
            }
        }
    }
    Ok(())
}

#[cfg(all(test, unix))]
#[test]
fn restores_terminal_after_event_error() {
    use rustix::{pty, termios};
    use std::os::unix::ffi::OsStrExt;
    const CHILD: &str = "AGBURN_TERMINAL_ERROR_TEST";
    if std::env::var_os(CHILD).is_some() {
        let error = with_terminal(|| {
            assert!(terminal::is_raw_mode_enabled()?);
            Err(io::Error::other("event failed"))
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "event failed");
        return;
    }
    let master = pty::openpt(pty::OpenptFlags::RDWR | pty::OpenptFlags::NOCTTY).unwrap();
    pty::grantpt(&master).unwrap();
    pty::unlockpt(&master).unwrap();
    let name = pty::ptsname(&master, Vec::new()).unwrap();
    let slave = std::fs::File::options()
        .read(true)
        .write(true)
        .open(std::ffi::OsStr::from_bytes(name.as_bytes()))
        .unwrap();
    let raw_flags =
        termios::LocalModes::ICANON | termios::LocalModes::ECHO | termios::LocalModes::ISIG;
    let before = termios::tcgetattr(&slave).unwrap().local_modes & raw_flags;
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .env(CHILD, "1")
        .args([
            "--exact",
            "interactive::restores_terminal_after_event_error",
            "--nocapture",
        ])
        .stdin(slave.try_clone().unwrap())
        .stdout(std::process::Stdio::piped())
        .output()
        .unwrap();
    assert!(result.status.success());
    assert!(String::from_utf8_lossy(&result.stdout).contains("\x1b[0m\x1b[?25h\x1b[?1049l"));
    assert_eq!(
        termios::tcgetattr(&slave).unwrap().local_modes & raw_flags,
        before
    );
}

#[test]
fn clipping_counts_wide_characters_and_preserves_combining_marks() {
    let width = 3;
    assert_eq!(clip("e\u{301}界x", width), "e\u{301}界");
    assert_eq!(clip("界", 1), "");
}

#[test]
fn clipping_counts_emoji_presentation_at_the_boundary() {
    let emoji_columns = 2;
    assert_eq!(clip("❤️x", emoji_columns), "❤️");
}

#[test]
fn cleanup_failure_reaches_shutdown() {
    let refresh = Refresh {
        cancelled: Arc::new(AtomicBool::new(true)),
        worker: thread::spawn(|| Err(PricingError::Cleanup("reap failed".into()))),
    };
    assert_eq!(refresh.finish().unwrap_err().to_string(), "reap failed");
}

#[test]
fn pending_refresh_animates_until_completion_without_queueing_another_run() {
    let now = Instant::now();
    let interval = Duration::from_secs(super::DEFAULT_INTERVAL_SECS);
    let (send, receive) = std::sync::mpsc::channel();
    let mut collection = Collection::Running(
        Refresh {
            cancelled: Arc::new(AtomicBool::new(false)),
            worker: thread::spawn(move || {
                receive.recv().unwrap();
                Ok((WatchReport::default(), Summary::default(), Vec::new()))
            }),
        },
        now,
    );
    collection.request();
    let first = collection.indicator(now).unwrap();
    assert_ne!(collection.indicator(now + FRAME_INTERVAL).unwrap(), first);
    send.send(()).unwrap();
    collection.finish(now).unwrap().unwrap();
    assert_eq!(collection.indicator(now + FRAME_INTERVAL), None);
    assert!(!collection.due(now, interval));
    assert!(collection.due(now + interval, interval));
}
