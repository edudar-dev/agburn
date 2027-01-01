use crate::metadata::{Metadata, SessionKey};
use crate::pricing::session::{ModelUsage, PricedSession};
use crate::timestamps::Timestamp;
use std::collections::HashMap;

pub const UNATTRIBUTED_MODEL: &str = "(unattributed)";
/// Smaller cost remainders are float noise: they round to zero in every output format.
const COST_NOISE: f64 = 0.000_000_5;

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub key: SessionKey,
    pub launcher: Option<Launcher>,
    pub source: Option<&'static str>,
    pub title: String,
    main_cost: f64,
    subagent_cost: f64,
    pub subagents: usize,
    pub input_tokens: u64,
    pub cache_tokens: u64,
    pub output_tokens: u64,
    pub started: Option<Timestamp>,
    pub updated: Option<Timestamp>,
    pub share_pct: f64,
    models: Vec<ModelUsage>,
}

/// The launching session's identity and display title, retained across row limits.
#[derive(Clone, Debug, PartialEq)]
pub struct Launcher {
    pub key: SessionKey,
    pub title: String,
}

impl Row {
    /// Resolve launchers against the full metadata even when their rows were filtered out.
    pub fn link_launcher(&mut self, metadata: &Metadata) {
        self.launcher = metadata
            .launches
            .as_ref()
            .and_then(|facts| facts.launcher(&self.key))
            .map(|key| Launcher {
                key: key.clone(),
                title: metadata.title(key),
            });
    }

    fn new(key: SessionKey, metadata: &Metadata) -> Self {
        Self {
            launcher: None,
            source: metadata.get(&key).and_then(|record| record.source),
            title: metadata.title(&key),
            key,
            main_cost: 0.0,
            subagent_cost: 0.0,
            subagents: 0,
            input_tokens: 0,
            cache_tokens: 0,
            output_tokens: 0,
            started: None,
            updated: None,
            share_pct: 0.0,
            models: Vec::new(),
        }
    }

    fn add_record(&mut self, session: &PricedSession, metadata: &Metadata) -> Result<(), String> {
        self.input_tokens = add_tokens(self.input_tokens, session.input_tokens, "input")?;
        self.cache_tokens = add_tokens(self.cache_tokens, session.cache_tokens, "cache")?;
        self.output_tokens = add_tokens(self.output_tokens, session.output_tokens, "output")?;
        for usage in &session.models {
            add_usage(&mut self.models, usage)?;
        }

        let session_meta = metadata.get(&session.key);
        let start = earliest(session.started, session_meta.and_then(|r| r.started));
        let end = latest(
            latest(session.updated, session_meta.and_then(|r| r.updated)),
            start,
        );
        self.started = earliest(self.started, start);
        self.updated = latest(self.updated, end);
        Ok(())
    }

    fn finish_models(&mut self) -> Result<(), String> {
        if let Some(remainder) = unattributed_usage(self) {
            add_usage(&mut self.models, &remainder)?;
        }
        self.models.sort_by(|left, right| {
            right
                .cost
                .total_cmp(&left.cost)
                .then_with(|| left.model.cmp(&right.model))
        });
        Ok(())
    }

    pub fn main_cost(&self) -> f64 {
        self.main_cost
    }

    pub fn subagent_cost(&self) -> f64 {
        self.subagent_cost
    }

    /// Usage by model across the whole tree, costliest first. Tree usage that no model
    /// accounts for is listed as [`UNATTRIBUTED_MODEL`].
    pub fn models(&self) -> &[ModelUsage] {
        &self.models
    }

    /// The finite, unrounded sum validated during row construction.
    pub fn total_cost(&self) -> f64 {
        self.main_cost + self.subagent_cost
    }

    /// Overflow-free sum of input, cache, and output tokens.
    pub fn total_tokens(&self) -> u128 {
        u128::from(self.input_tokens)
            + u128::from(self.cache_tokens)
            + u128::from(self.output_tokens)
    }

    /// Percentage of input + cache tokens served from cache, rounded to one decimal place.
    pub fn cache_pct(&self) -> Option<f64> {
        cache_pct(self.input_tokens, self.cache_tokens)
    }

    /// Non-negative whole seconds elapsed between `started` and `updated`.
    pub fn duration_seconds(&self) -> Option<u64> {
        match (self.started, self.updated) {
            (Some(started), Some(updated)) => {
                Some(updated.signed_duration_since(started).num_seconds().max(0) as u64)
            }
            _ => None,
        }
    }
}

impl ModelUsage {
    /// `None` when ccusage priced none of this usage, so it is not shown as free.
    pub fn known_cost(&self) -> Option<f64> {
        (!self.is_unpriced || self.cost > 0.0).then_some(self.cost)
    }

    /// Same definition as [`Row::cache_pct`].
    pub fn cache_pct(&self) -> Option<f64> {
        cache_pct(self.input_tokens, self.cache_tokens)
    }
}

fn cache_pct(input_tokens: u64, cache_tokens: u64) -> Option<f64> {
    let denom = u128::from(input_tokens) + u128::from(cache_tokens);
    (denom > 0).then(|| round_tenths(cache_tokens as f64 / denom as f64 * 100.0))
}

/// Filter rows by inclusive `updated >= cutoff`, apply `limit`, and compute `share_pct`
/// over the resulting displayed rows.
pub fn select(mut rows: Vec<Row>, cutoff: Option<Timestamp>, limit: Option<usize>) -> Vec<Row> {
    if let Some(cutoff) = cutoff {
        rows.retain(|row| row.updated.is_some_and(|updated| updated >= cutoff));
    }
    if let Some(limit) = limit {
        rows.truncate(limit);
    }
    let total_cost: f64 = rows.iter().map(Row::total_cost).sum();
    let total_tokens: u128 = rows.iter().map(Row::total_tokens).sum();
    for row in &mut rows {
        row.share_pct = if total_cost > 0.0 {
            round_tenths(row.total_cost() / total_cost * 100.0)
        } else if total_tokens > 0 {
            round_tenths(row.total_tokens() as f64 / total_tokens as f64 * 100.0)
        } else {
            0.0
        };
    }
    rows
}

fn round_tenths(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// Root key to contributing session keys. Each subagent row holds only its own usage
/// in main_cost. The root report's share_pct applies only to the selected roots.
pub type Subagents = HashMap<SessionKey, HashMap<SessionKey, Row>>;

/// Selected roots and the individual contributions to each root's subagent subtotal.
#[derive(Debug, Default)]
pub struct WatchReport {
    pub rows: Vec<Row>,
    pub subagents: Subagents,
}

/// Apply the window and limit to roots only, keeping each selected root's descendants.
pub fn watch_report(
    sessions: &[PricedSession],
    metadata: &Metadata,
    cutoff: Option<Timestamp>,
    limit: Option<usize>,
) -> Result<WatchReport, String> {
    let mut subagents = Subagents::new();
    let mut rows = select(
        fold(sessions, metadata, Some(&mut subagents))?,
        cutoff,
        limit,
    );
    let mut selected = Subagents::new();
    for row in &mut rows {
        row.link_launcher(metadata);
        if let Some(mut group) = subagents.remove(&row.key) {
            for subagent in group.values_mut() {
                subagent.finish_models()?;
            }
            selected.insert(row.key.clone(), group);
        }
    }
    Ok(WatchReport {
        rows,
        subagents: selected,
    })
}

/// Fold complete same-agent trees, adding up every priced record of a session: a resumed
/// session is priced one record per file, each holding only that file's usage. A record
/// equal to one already counted is skipped.
/// Root titles preserve explicit empty strings; absent titles become `(untitled)`.
/// Reject non-finite costs and overflowing cost/token sums without changing inputs.
/// Merge activity timestamps across each tree and sort by descending `updated` instant
/// (missing timestamps last), then descending root ID, then Claude, Codex, Antigravity.
pub fn build_rows(sessions: &[PricedSession], metadata: &Metadata) -> Result<Vec<Row>, String> {
    fold(sessions, metadata, None)
}

fn fold(
    sessions: &[PricedSession],
    metadata: &Metadata,
    mut subagents: Option<&mut Subagents>,
) -> Result<Vec<Row>, String> {
    let mut counted: HashMap<&SessionKey, Vec<&PricedSession>> = HashMap::new();
    let mut roots = HashMap::new();
    for session in sessions {
        let records = counted.entry(&session.key).or_default();
        if records.contains(&session) {
            continue;
        }
        let is_first_record = records.is_empty();
        records.push(session);
        if !session.cost.is_finite() {
            return Err(format!("non-finite cost for {:?}", session.key));
        }
        let root = metadata.root_of(&session.key);
        let row = roots
            .entry(root.clone())
            .or_insert_with(|| Row::new(root, metadata));
        if session.key == row.key {
            row.main_cost = add_cost(row.main_cost, session.cost)?;
        } else {
            if let Some(groups) = subagents.as_deref_mut() {
                let subagent = groups
                    .entry(row.key.clone())
                    .or_default()
                    .entry(session.key.clone())
                    .or_insert_with(|| Row::new(session.key.clone(), metadata));
                subagent.main_cost = add_cost(subagent.main_cost, session.cost)?;
                subagent.add_record(session, metadata)?;
            }
            row.subagent_cost = add_cost(row.subagent_cost, session.cost)?;
            if is_first_record {
                row.subagents = row
                    .subagents
                    .checked_add(1)
                    .ok_or("subagent count exceeds usize")?;
            }
        }
        add_cost(row.main_cost, row.subagent_cost)?;
        row.add_record(session, metadata)?;
    }
    let mut rows: Vec<Row> = roots.into_values().collect();
    for row in &mut rows {
        row.finish_models()?;
    }
    sort_by_updated(&mut rows);
    Ok(rows)
}

/// Restore the report's original order after an interactive cost sort.
pub fn sort_by_updated(rows: &mut [Row]) {
    rows.sort_by(|left, right| {
        right
            .updated
            .cmp(&left.updated)
            .then_with(|| right.key.id.cmp(&left.key.id))
            .then_with(|| left.key.agent.cmp(&right.key.agent))
    });
}

fn add_usage(models: &mut Vec<ModelUsage>, usage: &ModelUsage) -> Result<(), String> {
    let Some(total) = models.iter_mut().find(|total| total.model == usage.model) else {
        models.push(usage.clone());
        return Ok(());
    };
    total.cost = add_cost(total.cost, usage.cost)?;
    total.is_unpriced |= usage.is_unpriced;
    total.input_tokens = add_tokens(total.input_tokens, usage.input_tokens, "input")?;
    total.cache_tokens = add_tokens(total.cache_tokens, usage.cache_tokens, "cache")?;
    total.output_tokens = add_tokens(total.output_tokens, usage.output_tokens, "output")?;
    Ok(())
}

/// The part of the tree's totals that its per-model usage does not account for.
fn unattributed_usage(row: &Row) -> Option<ModelUsage> {
    let remaining = |total: u64, field: fn(&ModelUsage) -> u64| {
        row.models
            .iter()
            .fold(total, |rest, usage| rest.saturating_sub(field(usage)))
    };
    let cost = row.total_cost() - row.models.iter().map(|usage| usage.cost).sum::<f64>();
    let remainder = ModelUsage {
        model: UNATTRIBUTED_MODEL.into(),
        cost: if cost > COST_NOISE { cost } else { 0.0 },
        is_unpriced: false,
        input_tokens: remaining(row.input_tokens, |usage| usage.input_tokens),
        cache_tokens: remaining(row.cache_tokens, |usage| usage.cache_tokens),
        output_tokens: remaining(row.output_tokens, |usage| usage.output_tokens),
    };
    let has_usage = remainder.cost > 0.0
        || remainder.input_tokens > 0
        || remainder.cache_tokens > 0
        || remainder.output_tokens > 0;
    has_usage.then_some(remainder)
}

fn earliest(left: Option<Timestamp>, right: Option<Timestamp>) -> Option<Timestamp> {
    match (left, right) {
        (Some(left), Some(right)) => Some(left.min(right)),
        (Some(ts), None) | (None, Some(ts)) => Some(ts),
        (None, None) => None,
    }
}

fn latest(left: Option<Timestamp>, right: Option<Timestamp>) -> Option<Timestamp> {
    match (left, right) {
        (Some(left), Some(right)) => Some(left.max(right)),
        (Some(ts), None) | (None, Some(ts)) => Some(ts),
        (None, None) => None,
    }
}

fn add_cost(left: f64, right: f64) -> Result<f64, String> {
    let sum = left + right;
    if sum.is_finite() {
        Ok(sum)
    } else {
        Err("tree cost sum is not finite".into())
    }
}

fn add_tokens(left: u64, right: u64, field: &str) -> Result<u64, String> {
    left.checked_add(right)
        .ok_or_else(|| format!("tree {field} token sum exceeds u64"))
}
