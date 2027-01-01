# Changelog

## Unreleased

## 0.7.0 — 2026-12-31

- Explorer: show the subagent count and subtotal together in the session inspector.

- CLI: use Subagents and Subagent cost throughout. Breaking change for CSV, JSON and
  JSONL consumers: read `subagents` instead of `kids` and `subagent_cost` instead of
  `child_cost`.

- CLI: use the first prompt for untitled Antigravity sessions.
- Watch: show the source app for known Antigravity data folders in session details.

- CLI: add `launched_by` to JSON and JSONL. A single-agent `-a` filter disables discovery.

- Watch: link Antigravity shell commands to Claude, Codex and Antigravity sessions.

- Watch: show launchers for Claude CLI sessions.

- Watch: link Codex commands to Antigravity CLI and `codex exec` sessions, and Claude
  commands to `codex exec` sessions.

- Watch: show `Launched by` in Antigravity CLI details when a unique Claude session
  matches the starting folder and command interval.

- Website: find the latest installers without GitHub's rate-limited API, and stop caching
  errors.
- Website: show the current watch views, with sessions and subagents to pick from.
- Website: use the edudar.dev tools' shared layout, with an install picker, quick start
  and sample receipts.

## 0.6.0 — 2026-12-30

- Watch: stop scanning session files when you quit with q or Ctrl+C.

- CLI: always display three decimal places for costs in pretty and watch output.
- CLI: preserve large finite costs that overflow during rounding in reports and watch.
- CLI: group Antigravity workers from direct Telra spawn results, including per-session
  Telra buses, and handle metadata before the content in Telra and Tether results.
- CLI: fold Antigravity workers spawned through Telra or Tether into their caller's
  session when the spawn result identifies the worker's session.
- CLI: fit grouped inspector fields into three columns in stacked Explorer at 80–119 columns.
- CLI: align compact watch columns, mark the active sort and show three-decimal totals.
- CLI: highlight the active watch tab, report spend and shortcut keys in both Terracotta
  themes. Show the report total to three decimal places.
- CLI: share the report header, spend strip and contextual shortcuts across interactive
  watch views. Dashboard shows agent shares as bars. Table shows its model toggle in the footer.
- CLI: fit whole columns to the available terminal width in interactive Table.

- CLI: use sentence case for shortcut labels across interactive watch views.
- CLI: keep Explorer's tabs and report in place during manual and automatic refreshes.
- CLI: group Explorer's inspector fields and show short IDs and times. Enter opens
  full details.
- CLI: distinguish inspector labels, costs and subagent actions, and show each model's
  share of session cost on a visible track.
- CLI: fill Explorer's panes through the divider padding and empty rows in both themes.

- CLI: Explorer shows report spend, recent activity, contextual shortcuts and a
  proportional inspector in interactive watch.

- CLI: press Right in Explorer to inspect subagents and Left or Esc to return to the parent.
- CLI: press `2` in interactive watch to see total spend and each agent's share in Dashboard.

- CLI: Explorer and full details show model usage automatically in interactive watch.

- CLI: interactive watch adds terracotta themes, stable agent colors and cost bars in TOTAL.

- CLI: interactive `--watch` opens in Explorer. Press `3` for Table and `1` to return.
  Press `Enter` to inspect a session and `Esc` to return.

- CLI: interactive `--watch` shows the visible line range and scroll boundaries.

- CLI: interactive `--watch` marks the active sort column with a down arrow.

- CLI: interactive `--watch` keeps the selected session visible across redraws and refreshes.

- CLI: keep pipe separators when showing model breakdowns in interactive watch.

- Providers: scan Claude session files in parallel to shorten report startup, including
  the first table in interactive `--watch`.

- CLI: interactive watch animates refreshes and shows an empty window only after a
  successful report.

- CLI: interactive pretty `--watch` supports model toggles, scrolling, sorting, refresh
  and quit keys.

- CLI: show single models inline and indent breakdowns under MODEL in the `--by-model` table.

## 0.5.0 — 2026-12-23

- Providers: read archived Codex sessions, so they have activity times and archived
  subagents are folded into their parent.

## 0.4.0 — 2026-12-23

- CLI: `--by-model` breaks each session's burn down by model.
- Packaging: update the bundled ccusage to 20.1.4.
- Providers: read Antigravity titles and parent links for sessions from Orca, T3 Code and
  `~/.config/antigravity`.
- Website: serve the latest release's installers, not those of an old release, when the
  release lookup fails.
- Fixed: Antigravity `brain/` titles go to the right conversation when a parent folder's
  name contains a UUID.
- Fixed: a resumed Codex session that ccusage reports as several records is counted in
  full, not just one of them.
- Fixed: compressed Codex rollouts (`*.jsonl.zst`) are read, so their subagents fold into
  parent sessions and their activity times are filled in.

## 0.3.0 — 2026-12-09

- Publishing: fix PyPI uploads by running the publisher as a top-level workflow step.

- Publishing: automate npm, PyPI, and Homebrew releases and add guarded existing-release dispatch.

## 0.2.0 — 2026-12-01

- Providers: fold Antigravity subagents into their parent sessions.
- Render: align the `CHILD` column header in pretty output.
- Installers: print installed `agburn` and `ccusage` versions in the post-install status.

## 0.1.0

First packaged release, ported from the single-file `ai_usage.sh` and cut over to the
native Rust CLI.

- Native Rust `agburn` binary invoking a sibling `ccusage` executable (or `AGBURN_CCUSAGE`)
  with `DO_NOT_TRACK=1` and no runtime package fetching by default.
- Fixed: agent-scoped trees and accounting keep identical session IDs across different
  agents separate.
- Fixed: unified Codex `inputTokens` are no longer reduced twice by cache reads.
- Fixed: nested Codex parent metadata (`payload.source.subagent.thread_spawn.parent_thread_id`)
  is folded into its parent tree.
- Fixed: Antigravity subagent sessions (`trajectory_metadata_blob` parent links) are folded
  into their parent session.
- Fixed: per-file metadata errors and structurally malformed records degrade gracefully
  with stderr warnings instead of aborting the report.
- Fixed: strict pricing envelope and numeric validation rejects malformed output and
  non-finite costs or tokens instead of producing silent empty reports or invalid JSON.
- Fixed: `--today` resolves local midnight across DST transitions and advances across date
  rollovers in `--watch` mode.
- Fixed: long final Codex JSONL records (>4096 bytes) preserve last activity times.
- Fixed: Antigravity text-format octal/hex byte escapes and literal Unicode titles decode
  properly.
- Fixed: pretty table output sanitizes line-breaking and terminal control characters in
  titles while preserving structured CSV/JSON/JSONL values.
- Fixed: closed output pipes exit cleanly without a traceback while preserving watch
  terminal cleanup.
- `-a <agent>` invokes `ccusage <agent> session --json` to scope pricing collection to the
  selected agent.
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
