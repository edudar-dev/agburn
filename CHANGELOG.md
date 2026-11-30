# Changelog

## 0.1.0 — unreleased

First packaged release, ported from the single-file `ai_usage.sh`.

- Installable `agburn` command; stdlib only, Python 3.9+.
- Fixed: non-ASCII Antigravity titles were garbled.
- Fixed: timestamps are compared as datetimes, not strings.
- Fixed: `--limit=N` / `-nN` were ignored when a time window was set.
- `--today`, `--since`, `--now` are now mutually exclusive; bad dates give a clear error.
- ccusage failures are reported instead of silently showing an empty table.
- Files untouched since the time window are skipped, and only the selected agent's files are read.
- `--watch` restores the terminal on any exit, prints the CSV header once, and rejects `--format json` (use the new `jsonl`).
