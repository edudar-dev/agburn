pub mod claude;

use std::path::Path;

use chrono::{DateTime, Utc};

use crate::timestamps::Timestamp;

pub use claude::collect_claude;

/// Returns true if `path` has a modification time strictly before `since`.
/// Returns false if `since` is `None` or if the modification time cannot be read.
pub(crate) fn stale(path: &Path, since: Option<Timestamp>) -> bool {
    let Some(cutoff) = since else {
        return false;
    };
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    let Ok(mtime) = meta.modified() else {
        return false;
    };
    DateTime::<Utc>::from(mtime) < cutoff.with_timezone(&Utc)
}
