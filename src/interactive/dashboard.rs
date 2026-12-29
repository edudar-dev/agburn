use super::Theme;
use agburn::{
    aggregate::Row,
    render::{Emphasis, WatchList, agent_name, clip, fmt_usd},
    timestamps::Timestamp,
};
use std::collections::BTreeMap;

/// Sum unrounded root costs by canonical agent name.
fn spend(roots: impl Iterator<Item = (&'static str, f64)>) -> BTreeMap<&'static str, f64> {
    let mut totals = BTreeMap::new();
    for (name, cost) in roots {
        *totals.entry(name).or_default() += cost;
    }
    totals
}

#[test]
fn spend_includes_every_agent_and_sums_before_rounding() {
    let roots = [
        ("a", 0.0004),
        ("b", 2.0),
        ("c", 3.0),
        ("d", 4.0),
        ("a", 0.0004),
    ];
    let totals = spend(roots.into_iter());
    assert_eq!(totals.len(), 4);
    assert_eq!(totals["a"], 0.0008);
    assert_eq!(totals["d"], 4.0);
}

/// Spend and time scope of the complete last successful root selection.
#[derive(Default, Debug)]
pub(super) struct Summary {
    cutoff: Option<Timestamp>,
    limit: Option<usize>,
    count: usize,
    total: f64,
    agents: BTreeMap<&'static str, f64>,
}

#[test]
fn scope_tracks_the_cutoff_of_each_report() {
    let first = chrono::DateTime::parse_from_rfc3339("2025-01-01T00:00:00Z").unwrap();
    let next = first + chrono::Days::new(1);
    for cutoff in [first, next] {
        let summary = Summary::new(&[], Some(cutoff), None).unwrap();
        assert!(
            summary.lines(Theme::terminal(), 80, 1, &summary.compact_headline())[0]
                .contains(&cutoff.date_naive().to_string())
        );
    }
}

#[test]
fn strip_handles_negative_costs_without_exceeding_the_terminal() {
    let summary = Summary {
        total: 1.0,
        agents: BTreeMap::from([("claude", 2.0), ("codex", -1.0)]),
        ..Summary::default()
    };
    assert!(summary.strip(Theme::terminal(), 120).is_empty());
}

impl Summary {
    pub(super) fn new(
        rows: &[Row],
        cutoff: Option<Timestamp>,
        limit: Option<usize>,
    ) -> Result<Self, String> {
        let total: f64 = rows.iter().map(Row::total_cost).sum();
        let agents = spend(
            rows.iter()
                .map(|row| (agent_name(row.key.agent), row.total_cost())),
        );
        if !total.is_finite() || agents.values().any(|cost| !cost.is_finite()) {
            return Err("selected cost sum is not finite".into());
        }
        Ok(Self {
            cutoff,
            limit,
            count: rows.len(),
            total,
            agents,
        })
    }

    pub(super) fn scope(&self, window: &agburn::window::WindowMode) -> String {
        let scope = match window {
            agburn::window::WindowMode::Today => "today".to_owned(),
            agburn::window::WindowMode::Now(_) => "since launch".to_owned(),
            agburn::window::WindowMode::Since(date) => format!("since {}", date.date_naive()),
            agburn::window::WindowMode::None => "all time".to_owned(),
        };
        let total = if self.total == 0.0 { 0.0 } else { self.total };
        format!("${total:.3}  {} · {scope}", self.sessions())
    }

    pub(super) fn strip(&self, theme: Theme, width: usize) -> String {
        if self.total <= 0.0 || self.agents.values().any(|&cost| cost < 0.0) {
            return String::new();
        }
        let mut strip = String::new();
        let mut end = 0.0_f64;
        for (&name, &cost) in &self.agents {
            let next = end + cost / self.total * width as f64;
            let cells = (next.round() as usize).saturating_sub(end.round() as usize);
            strip.push_str(&theme.details(name)("━".repeat(cells), true));
            end = next;
        }
        strip
    }

    fn sessions(&self) -> String {
        let noun = if self.count == 1 {
            "session"
        } else {
            "sessions"
        };
        format!("{} {noun}", self.count)
    }

    pub(super) fn compact_headline(&self) -> String {
        format!("  {}   {}", self.sessions(), fmt_usd(self.total))
    }

    fn headline(&self, label: &str) -> String {
        let mut text = format!("{label}   ");
        match self.cutoff {
            Some(cutoff) => text.push_str(&format!("since {}", cutoff.format("%Y-%m-%d %H:%M:%S"))),
            None => text.push_str("all time"),
        }
        if let Some(limit) = self.limit {
            text.push_str(&format!("   limit {limit}"));
        }
        text
    }

    /// Fit the summary above the list, leaving room for its selected row.
    pub(super) fn lines(
        &self,
        theme: Theme,
        width: usize,
        height: usize,
        label: &str,
    ) -> Vec<String> {
        if height == 0 {
            return Vec::new();
        }
        let mut lines = vec![theme.banner(clip(&self.headline(label), width), "")];
        let name_width = self.agents.keys().map(|name| name.len()).max().unwrap_or(0);
        let amount_width = self
            .agents
            .values()
            .map(|&value| fmt_usd(value).len())
            .max()
            .unwrap_or(0);
        const GAP: usize = 2;
        const PERCENT: usize = "100.0%".len();
        const SCALE: f64 = 100.0;
        let start = name_width + GAP;
        let columns = WatchList {
            agent_width: name_width,
            total: start..start + amount_width,
            ..WatchList::default()
        };
        let maximum = self.agents.values().copied().fold(0.0, f64::max);
        for (&name, &cost) in self.agents.iter().take(height - 1) {
            let percent = if self.total > 0.0 {
                SCALE * (cost / self.total)
            } else {
                0.0
            };
            let share = if maximum > 0.0 { cost / maximum } else { 0.0 };
            let amount = fmt_usd(cost);
            let percent = format!("{percent:.1}%");
            let line =
                format!("  {name:<name_width$}  {amount:>amount_width$}  {percent:>PERCENT$}");
            let mut styled = theme.session(clip(&line, width), &columns, name, share);
            let track = width.saturating_sub(line.len() + GAP);
            if track > 0 && self.total > 0.0 && self.agents.values().all(|&cost| cost >= 0.0) {
                let filled = ((cost / self.total).min(1.0) * track as f64).round() as usize;
                let paint = theme.inspector(name);
                styled.push_str("  ");
                styled.push_str(&paint(&"█".repeat(filled), Emphasis::Agent));
                styled.push_str(&paint(
                    &"░".repeat(track.saturating_sub(filled)),
                    Emphasis::Track,
                ));
            }
            lines.push(styled);
        }
        lines
    }
}
