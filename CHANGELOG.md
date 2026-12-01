# Changelog

## 0.1.0 — unreleased

First packaged release, ported from the single-file `ai_usage.sh`.

- Installable `agburn` command; stdlib only, Python 3.9+.
- Added a Cargo Rust prototype with `--help`/`--version`; Python remains the primary CLI.
- Fixed: non-ASCII Antigravity titles were garbled.
- Fixed: timestamps are compared as datetimes, not strings.
- Fixed: `--limit=N` / `-nN` were ignored when a time window was set.
- `--today`, `--since`, `--now` are now mutually exclusive; bad dates give a clear error.
- ccusage failures are reported instead of silently showing an empty table.
- Fixed: JSON and JSONL restore reference ID, time, duration and percentage display fields.
- Fixed: time windows retain lifetime child costs, tokens, titles and spans in active trees.
- Fixed: explicitly empty Codex index titles stay empty and replace earlier titles.
- Fixed: malformed Codex index IDs are skipped without losing later titles or other rows.
- Fixed: malformed Codex tail payloads are skipped while retaining the last valid activity.
- Fixed: pretty `--watch` prints `Stopped.` after interruption and terminal cleanup.
- Pretty costs show up to three decimal places, with at least two (for example, $0.005).
- Unrelated stale sessions skip activity reads; only the selected agent's metadata is read.
- `--watch` restores the terminal on any exit, prints the CSV header once, and rejects `--format json` (use the new `jsonl`).
