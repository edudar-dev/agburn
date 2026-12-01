use crate::metadata::{Metadata, SessionKey};
use crate::pricing::session::PricedSession;
use crate::timestamps::Timestamp;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub key: SessionKey,
    pub title: String,
    main_cost: f64,
    child_cost: f64,
    pub kids: usize,
    pub input_tokens: u64,
    pub cache_tokens: u64,
    pub output_tokens: u64,
    pub started: Option<Timestamp>,
    pub updated: Option<Timestamp>,
    pub share_pct: f64,
}

impl Row {
    pub fn main_cost(&self) -> f64 {
        self.main_cost
    }

    pub fn child_cost(&self) -> f64 {
        self.child_cost
    }

    /// The finite, unrounded sum validated during row construction.
    pub fn total_cost(&self) -> f64 {
        self.main_cost + self.child_cost
    }

    /// Overflow-free sum of input, cache, and output tokens.
    pub fn total_tokens(&self) -> u128 {
        u128::from(self.input_tokens)
            + u128::from(self.cache_tokens)
            + u128::from(self.output_tokens)
    }

    /// Percentage of input + cache tokens served from cache, rounded to one decimal place.
    pub fn cache_pct(&self) -> Option<f64> {
        let denom = u128::from(self.input_tokens) + u128::from(self.cache_tokens);
        if denom == 0 {
            None
        } else {
            Some(round_tenths(
                self.cache_tokens as f64 / denom as f64 * 100.0,
            ))
        }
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

/// Fold complete same-agent trees, counting only the first priced record per key.
/// Root titles preserve explicit empty strings; absent titles become `(untitled)`.
/// Reject non-finite costs and overflowing cost/token sums without changing inputs.
/// Merge activity timestamps across each tree and sort by descending `updated` instant
/// (missing timestamps last), then descending root ID, then Claude, Codex, Antigravity.
pub fn build_rows(sessions: &[PricedSession], metadata: &Metadata) -> Result<Vec<Row>, String> {
    let mut seen = HashSet::new();
    let mut roots = HashMap::new();
    for session in sessions {
        if !seen.insert(&session.key) {
            continue;
        }
        if !session.cost.is_finite() {
            return Err(format!("non-finite cost for {:?}", session.key));
        }
        let root = metadata.root_of(&session.key);
        let row = roots.entry(root.clone()).or_insert_with(|| Row {
            title: metadata
                .get(&root)
                .and_then(|record| record.title.clone())
                .unwrap_or_else(|| "(untitled)".into()),
            key: root,
            main_cost: 0.0,
            child_cost: 0.0,
            kids: 0,
            input_tokens: 0,
            cache_tokens: 0,
            output_tokens: 0,
            started: None,
            updated: None,
            share_pct: 0.0,
        });
        if session.key == row.key {
            row.main_cost = session.cost;
        } else {
            row.child_cost = add_cost(row.child_cost, session.cost)?;
            row.kids = row.kids.checked_add(1).ok_or("child count exceeds usize")?;
        }
        add_cost(row.main_cost, row.child_cost)?;
        row.input_tokens = add_tokens(row.input_tokens, session.input_tokens, "input")?;
        row.cache_tokens = add_tokens(row.cache_tokens, session.cache_tokens, "cache")?;
        row.output_tokens = add_tokens(row.output_tokens, session.output_tokens, "output")?;

        let session_meta = metadata.get(&session.key);
        let start = earliest(session.started, session_meta.and_then(|r| r.started));
        let end = latest(
            latest(session.updated, session_meta.and_then(|r| r.updated)),
            start,
        );
        row.started = earliest(row.started, start);
        row.updated = latest(row.updated, end);
    }
    let mut rows: Vec<Row> = roots.into_values().collect();
    rows.sort_by(|left, right| {
        right
            .updated
            .cmp(&left.updated)
            .then_with(|| right.key.id.cmp(&left.key.id))
            .then_with(|| left.key.agent.cmp(&right.key.agent))
    });
    Ok(rows)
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
