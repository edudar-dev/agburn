# agburn

See where your AI coding-agent spend goes, one row per session.

`agburn` joins cost and token data from [ccusage](https://github.com/ryoppippi/ccusage)
with session titles and activity times read from each agent's local files. Subagent
and child sessions are folded into their parent.

Supported agents: **Claude Code**, **Codex CLI**, **Antigravity** (IDE and CLI).

```
AGENT       | ID       | STARTED     | UPDATED     |    DUR |   TOTAL |    MAIN |   CHILD | KIDS |      IN |    CACHE |     OUT | CACHE% | CHAT NAME
claude      | 3f9c2a1b | 11-30 09:12 | 11-30 11:40 |  2h28m |  $14.20 |  $11.05 |   $3.15 |   +4 |  210.4k |   18.32M |   96.1k |    99% | Refactor billing export
codex       | 8d71e0c4 | 11-29 16:03 | 11-29 16:41 |    38m |   $2.87 |   $2.87 |   $0.00 |    0 |   88.0k |    1.21M |   12.5k |    93% | Fix flaky integration test
```

## Install

`agburn` is a native Rust binary distributed with a sibling `ccusage` executable
(`ccusage.exe` on Windows), so prebuilt installs require no Node.js, Bun, or Python
runtime. Prebuilt releases target `macos-arm64`, `macos-x64`, `linux-x64`, `linux-arm64`,
and `windows-x64`.

**npm / Bun:**

```bash
npm install -g @edudar.dev/agburn
# or
bun add -g @edudar.dev/agburn
```

**pip / uv:**

```bash
pip install agburn
# or
uv tool install agburn
```

**Standalone installers (macOS, Linux, Windows):**

`https://agburn.edudar.dev` serves the installers from the latest GitHub release. On macOS
and Linux (installs to `~/.local/bin` by default; supports `--version` / `AGBURN_VERSION`
and `--dir` / `AGBURN_INSTALL_DIR`):

```bash
curl -fsSL https://agburn.edudar.dev/install.sh | sh
# or pin a specific version:
curl -fsSL https://agburn.edudar.dev/install.sh | sh -s -- --version 0.5.0
```

On Windows PowerShell (installs to `%LOCALAPPDATA%\agburn\bin` by default; supports
`-Version` / `AGBURN_VERSION` and `-InstallDir` / `AGBURN_INSTALL_DIR`):

```powershell
irm https://agburn.edudar.dev/install.ps1 | iex
# or pin a specific version:
& ([scriptblock]::Create((irm https://agburn.edudar.dev/install.ps1))) -Version 0.5.0
```

**Homebrew (macOS / Linux):**

```bash
brew install edudar-dev/agburn/agburn
```

**From source:**

Building from source requires Rust 1.100.1+ and a C compiler/linker (for bundled SQLite and
Zstandard):

```bash
cargo install --path . --locked
```

At runtime, `agburn` invokes a sibling `ccusage` executable (`ccusage.exe` on Windows)
next to the `agburn` binary, or the command configured in `AGBURN_CCUSAGE` (for example,
`AGBURN_CCUSAGE="bunx ccusage@latest"` with [Bun](https://bun.sh)).

**Bundled `ccusage` updates & pricing-data network access:**

Prebuilt packages bundle a compiled `ccusage` binary pinned in
`packaging/ccusage-version.txt` and refreshed regularly with `agburn` releases. Reporting
never fetches executables at runtime unless you explicitly configure `AGBURN_CCUSAGE` to
use a package runner such as `bunx ...`. `agburn` always passes `DO_NOT_TRACK=1` to
`ccusage`; `ccusage` itself may still fetch model pricing data from the network unless
`--offline` or cached pricing data is used.

## Usage

```bash
agburn                      # 15 most recent sessions, all agents
agburn --today              # everything active today
agburn --since 2026-11-01 -a claude -p   # Claude only, with each session's % share
agburn --now --watch -i 30  # live view of sessions active since launch
agburn --today --by-model   # split each session's burn by model
agburn -f csv > usage.csv   # also: json, jsonl
```

With pretty output and both stdin and stdout connected to terminals, `--watch` opens
in Explorer. Press `Enter` for full session details and `Esc` to return. Use Page Up and
Page Down in details to see all models when the inspector runs out of room. Press `2` for
Dashboard to see spend by agent across all sessions in the report. Press `3` for Table and
`1` to return to Explorer. In Table, `--by-model`
starts with model breakdowns visible and `m` toggles them. Press `r` to refresh now and
`q` or Ctrl+C to quit. Up/Down selects a session and Page Up/Page Down moves by a
screenful, paging through long model breakdowns. In the status line, `1 + 3–4 of 5` means
line 1 stays visible while you page through model lines 3 and 4. The `>` cursor follows
the session across views, sorting, refresh and resize. The header stays fixed and long lines are
clipped. Press `s` to switch between last updated and total cost, highest first. Sorting
applies after the time window and limit. An animated indicator beside `Refreshing` shows
collection in progress.
The first report shows a loading message until it succeeds or fails. Only a successful
report with no selected sessions shows the empty message. Later refreshes and errors
keep the last successful report visible.
A refresh already in progress ignores `r`. Interactive Codex uses unified pricing from
launch. Piped output and machine formats keep their streaming behavior.

In Explorer, press Right on a session with children to see each child's share of CHILD.
Press Left or Esc to return to the parent.

Interactive watch uses color when `COLORTERM` is `truecolor` or `24bit`. It defaults to
dark and uses light colors when the last `COLORFGBG` field is 7 or 9–15. Set `NO_COLOR=1`
for plain text. Agent colors stay the same as the list changes. The bar behind TOTAL
compares each cost with the largest session total in the current list.

| Column | Meaning |
| --- | --- |
| TOTAL / MAIN / CHILD | Cost of the whole tree / the root session / its subagents |
| KIDS | Number of child sessions folded in |
| IN / CACHE / OUT | Uncached input (incl. cache writes) / cache reads / output incl. reasoning |
| CACHE% | Cache reads as a share of all input |

In the pretty table, `--by-model` puts MODEL after DUR. A single priced model appears on
the session line. For multiple models, the session shows their count and indented lines
list usage across the session and its subagents, costliest first. With `-p`, only session
lines show SHARE.

```text
AGENT        ID        STARTED      UPDATED         DUR  MODEL        TOTAL
claude       3f9c2a1b  11-30 09:12  11-30 11:40   2h28m  2 models     $4.00
                                                           model-a    $3.00
                                                           model-b    $1.00
codex        8d71e0c4  11-29 16:03  11-29 16:41     38m  model-c      $2.87
```

`(unattributed)` covers usage ccusage did not assign to a model. It appears inline
when alone and otherwise gets its own line outside the model count. A model without
a price keeps a detail line with `-` for its cost. MODEL shows `-` when usage is empty.

JSON and JSONL add a `models` array to each
session (`model`, `cost`, token counts, `cache_pct`; `cost` is `null` without a price).
CSV writes one line per session and model with a `model` column after `id`; cost and tokens
are that model's, and `main_cost`, `child_cost` and `share_pct` are empty.

Pretty costs show up to three decimal places, with at least two: `$0.005` or `$12.50`.
Costs are rounded to six decimals first; JSON, JSONL and CSV keep that precision.

Time windows select trees by latest activity; costs and tokens cover the whole tree's
lifetime. Stale Claude/Codex files in active trees are read to preserve titles and spans.
Unrelated stale sessions skip activity reads; Codex headers still supply parent links.
Only the selected agent's metadata files are read.

JSON and JSONL include `short_id` (the first eight ID characters), local-time
`started_fmt` / `updated_fmt` (`MM-DD HH:MM`), `duration_fmt` and `cache_pct_fmt` alongside
the raw fields. Missing display values use `-`; missing raw timestamps use an empty
string, while missing duration or cache percentage uses `null`. With `--pct` (one agent
required), both `share_pct` and `share_pct_fmt` are included; otherwise both are omitted.
CSV includes only raw fields and keeps its existing column order.

### Configuration

| Variable | Default | Purpose |
| --- | --- | --- |
| `AGBURN_CCUSAGE` | sibling `ccusage` (`ccusage.exe` on Windows) | Command used to run ccusage, e.g. `bunx ccusage@latest` or `npx ccusage@<version>` |

## Data sources & privacy

agburn only reads local files and never sends anything anywhere itself. It invokes a local
`ccusage` binary with `DO_NOT_TRACK=1` and performs no runtime `bunx` fetching unless you
explicitly set `AGBURN_CCUSAGE` to a package runner such as `bunx ...`. When `-a <agent>`
is specified, `agburn` invokes `ccusage <agent> session --json`; with `-a all` (the
default), it invokes `ccusage session --json` across its supported sources and filters
the result to `claude`, `codex`, and `antigravity`. `-a codex --by-model` also uses the
unified report, the only one with Codex cost per model.

| Agent | Files |
| --- | --- |
| Claude Code | `~/.claude/projects/**/*.jsonl`, `~/.config/claude/projects/**/*.jsonl` |
| Codex | `~/.codex/session_index.jsonl`, `~/.codex/{sessions,archived_sessions}/**/*.jsonl`, `*.jsonl.zst` |
| Antigravity | `{annotations,conversations,brain}/` in each Antigravity folder listed below |

Antigravity folders are the ones ccusage reads by default, where `*` is every
subfolder:

- `~/.gemini/antigravity*/`
- `~/.config/antigravity/` and `$XDG_CONFIG_HOME/antigravity/`
- Orca: `agy-sessions/*/` in `~/Library/Application Support/orca/`,
  `$XDG_CONFIG_HOME/orca/` (default `~/.config`), `%APPDATA%\orca\` and
  `$ORCA_USER_DATA_PATH`; also `~/.gemini/sessions/*/`
- T3 Code: `{userdata,dev}/providers/antigravity/*/antigravity-acp/` in `~/.t3/` and
  `$T3CODE_HOME`

`~` is `%USERPROFILE%` on Windows. agburn does not read ccusage's `ANTIGRAVITY_DATA_DIR`,
so sessions from folders named there have no title or parent link.

Output includes chat titles and the start of your first prompt; review it before sharing.

The Antigravity formats are undocumented and were reverse-engineered, so titles and
parent links there may disappear after an Antigravity update. Antigravity subagent
parent links are read from `trajectory_metadata_blob`, while `STARTED` remains a
filesystem birthtime (or mtime where unsupported) estimate.

## Development

Requires Rust 1.100.1 (also the minimum supported version) and a C compiler/linker for
bundled SQLite and Zstandard. Fetch locked crates first, then run the offline checks:

```bash
cargo fetch --locked
cargo fmt --check
cargo clippy --offline --locked --all-targets -- -D warnings
cargo test --offline --locked
```

`agburn` resolves a sibling native `ccusage` executable (`ccusage.exe` on Windows) from
an absolute `agburn` executable path, or parses `AGBURN_CCUSAGE` with POSIX quoting and
no shell expansion (empty commands, malformed quoting, and NUL are errors). Reporting
never fetches executables at runtime.

The pricing parser uses pinned `serde_json` 1.0.154 with its default `std` feature; its
runtime dependencies are `itoa`, `memchr`, `serde_core`, and `zmij`. All offer the MIT
license and require no additional native libraries. Timestamp parsing and local timezone
discovery use pinned `chrono` 0.4.45 with its `std` and `clock` features; it accepts
provider ISO calendar dates/times, UTC or numeric offsets, and naive UTC (fractions
truncate to microseconds, and fractional timezone offsets are unsupported). Chrono and
its `num-traits`/build-time `autocfg` dependencies offer MIT or Apache-2.0 licenses.
The model table uses `unicode-width` 0.2.3 (MIT or Apache-2.0) for terminal column
widths. It requires no native libraries.
Interactive watch uses `crossterm` 0.29.0 (MIT) with the `events` and `windows`
features for terminal input and modes. It uses OS terminal APIs and needs no separate
native library.
Antigravity SQLite state reading uses pinned `rusqlite` 0.43.0 with its `bundled` feature
(MIT license for `rusqlite`, public domain for bundled SQLite), which compiles SQLite
from source and requires a C compiler and native linker/build tools at build time with
no separate runtime SQLite install. Compressed Codex rollouts are read with pinned `zstd`
0.14.6 without default features (BSD-3-Clause), which compiles the bundled Zstandard C
library from source with the same build tools. The project's own code is MIT licensed.

Adding an agent: create `src/providers/<name>.rs` to collect metadata, register the
variant on `Agent` in `src/metadata.rs`, wire its pricing source in
`src/pricing/session.rs`, and hook its collector and CLI flag into `src/main.rs`.

### Publishing a release

Tagging `v*` builds all five targets, generates `SHA256SUMS.txt`, creates the GitHub
Release, then publishes npm (`@edudar.dev/agburn`), PyPI (`agburn`), and Homebrew
(`edudar-dev/homebrew-agburn`). Only published stable releases can reach registries.

In Actions, dispatch `release.yml` on the current default branch with `release_tag`
(e.g. `v0.2.0`), `channel` (`all`, `npm`, `pypi`, `homebrew`), and `dry_run` (defaults to
true). An empty tag builds and smoke-tests only. Backfills use existing archives and
verified checksums, with current packaging configuration and documentation; no old
assets are rebuilt or replaced. Disable `dry_run` to upload. Runs are serialized.
For older npm versions, set `npm_tag=backfill` to preserve `latest`. Older Homebrew
versions can be rendered in a dry run but cannot replace the current formula.

Before enabling uploads, confirm registry ownership and publishing authorization:

- Configure npm Trusted Publishing for all six packages: `@edudar.dev/agburn` and
  its `-darwin-arm64`, `-darwin-x64`, `-linux-arm64`, `-linux-x64`, `-win32-x64` packages.
  npm requires existing packages; bootstrap missing ones through an authenticated
  maintainer session or a temporary publishing credential, then configure trust.
- Configure PyPI's `agburn` publisher (a pending publisher supports a new project).
  Both registries must trust owner `edudar-dev`, repository `agburn`, workflow
  `release.yml`; any configured environment must match the workflow.
- Set Actions secret `HOMEBREW_TAP_TOKEN` with contents-write access to
  `edudar-dev/homebrew-agburn`. The source repository's token cannot write to the tap.

Trust and credentials still require confirmation. Check registry state before each
upload: cli-pack v1.1.0 does not skip existing npm versions or PyPI files. Use channel
selection for completed channels; stop for separately scoped retry support on partial
uploads. Before uploading older Homebrew releases without `release-meta.json`, verify
actual binary compatibility against the rendered formula's requirements.

## License

MIT
