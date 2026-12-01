# CLI readiness review

Status: Milestones 0–12 complete and verified locally; live release-tag publishing awaits
`v0.1.0`. Intentional exceptions and evidence are recorded below. Milestones 1–12 cover
all three agents, all four output formats, time windows, watch mode, `windows-latest` CI,
real-data reconciliation, primary-command cutover, Python removal, native release
artifacts, npm/Bun/pip delivery, sh/PowerShell installers, and the custom Homebrew tap.
Decision: implement agburn in Rust; preserve the agreed distribution channel order.
Reviewed: 2026-11-30, source revision `507fc0147f9c34de80b64748902fce9ab28f8af5`.

## Scope and conclusion

Reviewed every package module, test, README, packaging configuration and CI workflow.
The CLI installs and its happy paths work with synthetic inputs, but accounting defects
and unhandled input failures prevent calling the current implementation fully working.
All findings below describe the original reviewed revision. The original review added
only this document; subsequent implementation evidence is recorded under P00 progress.

Readiness means delivering the documented three-agent CLI reliably. Additional agents,
new flags and new data sources are not prerequisites. Severity follows AGENTS.md, including
its P0 classification for incorrect costs or totals; each finding states its trigger.

## Verified findings

### R01 — P00: time-window collection loses child costs

Locations: `src/agburn/providers/claude.py:23`, `src/agburn/providers/codex.py:32`,
`src/agburn/cli.py:70`, `src/agburn/aggregate.py:91`.
Skipping a stale child file also discards its parent relationship. Pricing still returns
all sessions, so the child becomes a separate root and is then removed by the cutoff.
Synthetic reproduction: an active parent costing 10 and an old child costing 2 produce
12 with complete metadata, but 10 with window-filtered metadata. This contradicts the
documented whole-tree TOTAL; comparison with the reference confirmed a port regression.
Preserve tree identity independently of activity scanning;
Claude links can come from paths, while Codex needs minimal header reads. Test both an
old child of an active root and active descendants of old ancestors, including titles.

### R02 — P0: different agents with the same ID share one accounting row

Locations: `src/agburn/aggregate.py:92`, `src/agburn/common.py:48`.
Deduplication includes the agent, but row keys and merged metadata do not. Claude and
Codex records with ID `same` and costs 1 and 2 produce one Codex row costing 3. Titles,
times and parent links can also leak between agents. Keep metadata and aggregation scoped
to each agent, or use agent-qualified keys throughout. Test identical root and child IDs
across agents, reversed input order, and filtered versus combined reports.

### R03 — P0: unified Codex input tokens are reduced twice

Location: `src/agburn/aggregate.py:105`.
The default command requests unified ccusage JSON, whose Codex `inputTokens` already
excludes cache reads and writes. The code subtracts cache reads again when they fit.
A normalized row with input 100, cache reads 40 and output 10 reports IN 60 and total
tokens 110 instead of IN 100 and total 150; CACHE% is also wrong. This was checked against
the [upstream adapter][codex-unified], revision
`a856d6e14234f3b4faa57228b5b296decc2a515b`. Normalize according to the report schema,
not just the agent name. Add unified `period`/`cacheReadTokens` fixtures, including cache
reads smaller than, equal to and larger than uncached input, plus cache writes.

### R04 — P0: nested Codex parent metadata is ignored

Location: `src/agburn/providers/codex.py:66`.
Only top-level parent fields are read. A valid session header containing only
`payload.source.subagent.thread_spawn.parent_thread_id` produces no parent link, so its
cost stays in a separate row. The nested representation is defined by the
[Codex protocol][codex-protocol]; the top-level field is optional. Support the nested
fallback with an explicit precedence rule. Test top-level, nested, conflicting and
malformed representations, and verify main/child costs through the CLI.

### R05 — P1: optional metadata file errors abort the whole report

Locations: `src/agburn/providers/claude.py:40`, `src/agburn/providers/codex.py:20`,
`src/agburn/cli.py:98`.
Claude session opens and Codex index opens are unguarded. Permission errors or files
removed between discovery and opening escape `main`, which only handles PricingError.
A synthetic PermissionError reproduces this. Handle expected filesystem errors per file,
retain priced rows and unaffected agents, and report degraded metadata on stderr.
Add separate regressions for each reader and for a disappearing file during collection.

### R06 — P1: structurally malformed Codex JSON crashes collection

Locations: `src/agburn/providers/codex.py:27`, `:49`, `:61`.
Valid JSON is not necessarily a valid record. A header with `payload: [1]` raises
AttributeError; an index record with `id: []` raises TypeError. Tail payloads and parent
IDs have similar unchecked assumptions. Validate object containers, nonempty string IDs,
titles and parents before using them. Skip malformed records deliberately and test that
later valid records and other agents still produce output. Validate Claude title types
too: a list currently escapes into the JSON `title` field.

### R07 — P1: invalid pricing output can masquerade as an empty report

Location: `src/agburn/pricing.py:36`.
`parse('ERROR: unavailable')` returns an empty list, and `{"session":42}` reaches
aggregation and raises TypeError. A `[INFO]` prefix before otherwise valid JSON causes
PricingError because the first bracket is treated as JSON. Validate supported envelopes
and list contents, distinguish valid empty results from invalid output, and define which
log prefixes are tolerated. Add parser and CLI error-path tests. The existing assertion
at `tests/test_cli.py:66` explicitly preserves the silent-empty defect and must change.

### R08 — P1: command configuration and process errors bypass CLI diagnostics

Locations: `src/agburn/pricing.py:19`, `:25`.
An unmatched quote in AGBURN_CCUSAGE raises ValueError; a non-executable command raises
PermissionError. Neither becomes PricingError, so the CLI prints a traceback. Empty
settings attempt to execute `session`. Validate a nonempty command and translate shlex
and expected spawn errors into actionable PricingError messages. Mock the subprocess
boundary to test argv, quoting, missing executable, permission denial, timeout, nonzero
exit, stderr decoding and successful stdout parsing without network access.

### R09 — P1: invalid numeric values escape validation

Locations: `src/agburn/aggregate.py:54`, `:61`, `src/agburn/render.py:67`.
`inputTokens: Infinity` raises OverflowError. A cost of `"NaN"` survives aggregation and
is emitted as bare NaN, which is not valid JSON. Other invalid numeric strings silently
become zero. Validate finite costs and valid token counts at the pricing boundary and
surface bad input explicitly rather than presenting fabricated zero usage. Test invalid
types, non-finite values, zero and large valid counts; require strict JSON serialization.

### R10 — P1: --today uses the wrong midnight offset on DST transition days

Location: `src/agburn/cli.py:62`.
The launch datetime carries a fixed local offset; replacing its hour preserves that
offset even when midnight had a different offset. With America/Los_Angeles on 2026-11-01
after the transition, the cutoff is midnight -08:00 instead of midnight -07:00, excluding
the first hour of the day. Resolve the local calendar date's midnight using the system
timezone rules. Test both DST transitions and exact cutoff inclusion without sleeps.

### R11 — P1: --today --watch never advances to the next day

Locations: `src/agburn/cli.py:92`, `:110`.
The cutoff is computed once before the watch loop. A two-refresh synthetic clock spanning
two dates confirms the same cutoff is reused. Recompute a calendar-relative --today
cutoff on refresh; keep --since and --now anchored. Test rollover with an injected clock,
including a DST boundary. This is a separate fix from resolving midnight's offset.

### R12 — P2: a large final Codex record hides the last activity time

Locations: `src/agburn/providers/codex.py:43`, `:57`.
If the final JSONL record exceeds 4096 bytes, the tail contains no complete final record.
A 5000-character final payload at 10:00 leaves the provider's end at its 09:00 start.
This breaks duration and can affect filtering when pricing has no usable lastActivity.
Scan backward until a complete timestamped record is available, handling partial writes
without an arbitrary record-size assumption. Test long records and truncated final lines.

### R13 — P2: Antigravity text-format escapes still corrupt titles

Location: `src/agburn/providers/antigravity.py:22`.
The unescaper removes the backslash from unsupported escapes. The valid protobuf text
title `Caf\303\251` becomes `Caf303251`, not Café. Support byte escapes while preserving
literal Unicode, following the [text-format specification][protobuf-text]. Add octal,
hexadecimal, quote, slash and literal-Unicode tests, including malformed escapes.
This is a verified format-compatibility defect, not a claim about its local frequency.

### R14 — P2: pretty output renders raw title control characters

Location: `src/agburn/render.py:108`.
A title containing a newline creates extra table rows, and an ESC sequence reaches the
terminal unchanged. Antigravity's unescaper can itself introduce newlines. Normalize
line-breaking and terminal control characters for pretty output while preserving Unicode
and the structured-format title value. Test multiline titles and ANSI sequences through
the public renderer; verify CSV quoting and JSON/JSONL round trips separately.

### R15 — P2: a closed output pipe raises an unhandled exception

Locations: `src/agburn/cli.py:97`, `:123`.
A synthetic stdout raising BrokenPipeError escapes main. The same path occurs when a
downstream pipeline consumer exits early. Handle closed pipes at the CLI boundary with
an intentional exit status and no traceback; keep alternate-screen cleanup reliable.
Test one-shot and watch output without timing-dependent shell pipelines.

### R16 — P2: agent selection does not scope the pricing process

Locations: `src/agburn/cli.py:71`, `src/agburn/pricing.py:23`.
The metadata readers honor -a, but ccusage always receives `session --json`. Upstream's
[unified command][ccusage-readme] loads every detected source, including sources outside
agburn's supported three. Filtering happens only after that work. Pass the selected
source to a compatible pricing command or source filter, then normalize that report's
schema explicitly; focused reports cannot simply be substituted for unified records.
Test actual argv and selected-source isolation. No performance improvement is claimed
without measurement; clarify the delegated reader's scope in the privacy documentation.

### R17 — P00: port drops reference JSON fields without a documented migration

Location: `src/agburn/render.py:42`; reference `ai_usage.sh:206` and `:230`.
The reference JSON includes short_id, started_fmt, updated_fmt, duration_fmt and
cache_pct_fmt; with --pct it also includes share_pct_fmt. The package omits them.
Restore the reference fields and add exact JSON contract tests, with and without --pct. A synthetic reference/package comparison also confirmed R01 while default Claude
cost/token rollup matched. Keep the local reference until these translation gaps close;
complete the P00 gate below before beginning any Rust implementation.

## Coverage gaps and strength of evidence

The existing 23 tests pass. Coverage measured with branch instrumentation is 447/551
statements (81.1%) and 129/184 branches (70.1%); coverage.py's combined figure is 78.4%.
Execution coverage does not establish that assertions verify the executed behavior.

| Area | Existing evidence | Missing regression evidence |
| --- | --- | --- |
| Pricing | Three parser examples; mocked PricingError | Subprocess boundary, real report schema, R07–R09 |
| Watch | Rejects JSON watch | Entire loop, TTY cleanup, retry/recovery, header once, interruption |
| Date/limits | Bad arguments; explicit limit with --since | Default 15, unlimited window, --today/--now, DST and rollover |
| Rollup | One parent/child pair per main provider | Deep trees, missing roots, cycles, collisions, stale links |
| Shares | Positive-cost shares approximately sum to 100 | Exact per-row values, token fallback, all-zero input, limited denominator |
| Providers | Basic titles, spans, missing dirs, stale JSONL | Wrong types, filesystem races, legacy Claude root, long Codex records |
| Antigravity | Literal Unicode and filesystem span | DB worker branch, CLI fallback, brain fallback, malformed/locked DB |
| Rendering | Pretty substrings, CSV agent set, JSON share | JSONL, empty output, exact fields, quoting, Unicode, formatting boundaries |
| Distribution | CI uses editable install | Built-wheel console/module smoke tests in CI |

`tests/test_aggregate.py:36` can pass solely because the first ID is Claude, without
checking ordering. Its share-sum assertion also permits incorrect per-row allocation.
Replace these with exact expected ordered IDs and individual shares. Split multi-behavior
tests so failures identify a specific contract. Add deterministic clock and subprocess
fixtures; keep all automated inputs synthetic and all writes under tmp_path.

The Codex fixture at `tests/conftest.py:67` mixes a cache-inclusive input convention with
an independent reasoning count. It does not model the default unified report. Upstream
[Codex token semantics][codex-token-semantics] also specify that reasoning is already
included in output. Decide whether alternate report schemas are supported; if retained,
normalize them separately and test reasoning without double counting. Do not use this
fixture's current expected values as proof of the default integration contract.

## Functionality and documentation decisions still needed

- Antigravity has no parent-link extraction (`src/agburn/providers/antigravity.py:30`). Its
  swarm regex supplies a title only. Verify whether the documented files expose reliable
  relationships; implement and test those or explicitly narrow the rollup promise.
- Antigravity STARTED is filesystem birthtime, or mtime on systems without birthtime
  (`src/agburn/providers/antigravity.py:67`). Document this estimate and Linux duration limit;
  do not imply that it is a verified conversation creation time.
- Decide how to expose unknown or estimated prices. Upstream reports
  [pricing availability][ccusage-json], but pricing.parse currently discards the envelope
  and renders affected costs as ordinary numbers. A stderr diagnostic could preserve
  existing columns; any output-schema change needs agreement.
- State that time windows select sessions by latest activity and display lifetime tree
  costs, rather than spend incurred within the window. Define watch CSV/JSONL as repeated
  snapshots: consumers must not sum repeated rows as new usage.
- Document all flags and aliases, defaults, SHARE's displayed-total denominator, empty
  outputs, output field meanings, error statuses and the tested ccusage version/schema.
  `@latest` currently makes that external contract change without a package release.
- Archived Codex sessions and custom agent homes are not documented data sources here.
  Their metadata is not collected even if ccusage prices them. Treat support as a separate
  scope decision requiring the README privacy-table update and maintainer agreement.

## P00: prove Python translation parity before rewriting

P00 is the maintainer's prerequisite priority, ahead of all Rust migration work. It covers
R01, R17 and complete reference-translation verification. Retain ai_usage.sh as a local
reference outside Git during Rust migration, as directed by the maintainer.
Do not create the Rust implementation while this gate is pending.

1. Build a synthetic reference/package comparison matrix covering all three providers,
   title precedence/fallbacks, parent trees, IDs, costs/tokens, timestamps, sorting, limits,
   time windows, percentages, pretty/CSV/JSON output and watch behavior. Control the home,
   clock, subprocess results and file mtimes; tests must not read real home or network.
2. Add failing Python regressions and fix R01 and R17 in separate logical commits. Test
   stale children/ancestors and exact JSON keys/values, including --pct display fields.
3. Record every observed difference. Preserve documented intentional fixes already made
   by the port; resolve any unapproved behavior/schema differences with the maintainer.
   Convert reference expectations into self-contained synthetic fixtures and assertions
   so the permanent suite does not depend on the retained local ai_usage.sh.
4. Run the completed parity suite, full pytest and Ruff checks, and the existing CI matrix
   on the final Python changes. Exercise affected agents/flags/formats on real local
   data outside the restricted worker; keep that output private. A blocked or skipped
   required check leaves this gate pending; the earlier 23 passing tests do not close it.
5. Review the parity evidence and confirm no unresolved translation gaps, preserving
   the listed intentional exceptions. Retain the local ai_usage.sh outside Git during
   migration; permanent tests remain self-contained.
   Fix malformed-input translation gaps before this gate closes. The Codex tail/index-ID
   gaps are covered below; remaining shared R06 validation defects are Rust targets.

## P00 progress and evidence

The first test-only baseline increment is independently verified. It adds 19 permanent
synthetic cases in `tests/test_reference_baseline.py`; runtime behavior is unchanged.
The review findings above describe the reviewed revision and remain historical evidence.
The full P00 gate remains open; this increment does not establish complete parity.

| Matrix area | Verified coverage | Known Rust regression targets |
| --- | --- | --- |
| Provider metadata | Normal roots for all three providers; Claude precedence/fallbacks and legacy title aliases; Codex index fallback/overwrite and malformed tail/index-ID guards; Antigravity annotation, swarm DB, CLI and brain precedence; injected filesystem spans | R06 provider/title-type validation |
| Accounting and trees | Normal Claude/Codex trees; deduplication, IDs, costs, tokens, exact shares; R01 stale children/ancestors, root titles and full spans; deep and missing-root Codex/legacy Claude trees; cycle comparison | R02/R03/R04 accounting and topology |
| Selection and timestamps | Chronological order, limits, unlimited windows, agent selection, fixed-UTC windows, exact cutoffs, offset ordering and approved deterministic ties with limited shares; DST comparison | R10/R11 local-day boundaries and rollover |
| Rendering | Complete JSON/JSONL contracts with/without percentages, missing values and local times; unchanged CSV schema; pretty display cells; approved cost precision; duration/token thresholds; empty outputs with/without percentages; Unicode and multiline structured titles | R14 terminal control-character handling |
| Watch | Controlled pretty refreshes; TTY/non-TTY interruption and terminal cleanup before `Stopped.`; cleanup on unexpected exceptions; PricingError recovery before/after success; parseable CSV/JSONL and CSV header once despite errors; fixed --now launch anchor; date-rollover comparison | R10/R11 local-day boundaries and rollover |

A temporary harness extracted the local reference's Python body and replayed the same
19 baseline cases with a synthetic home, fixed UTC clock, controlled file mtimes and
fake ccusage subprocess results. Two additional probes checked JSON schema differences
and watch output. The permanent suite uses self-contained expectations and does not
require the reference script or the temporary harness. No real home or network was used.

Observed differences remain explicit:

- R17 (historical, now resolved): the port omitted reference JSON display fields.
  JSON and JSONL now restore `short_id`, `started_fmt`, `updated_fmt`, `duration_fmt`
  and `cache_pct_fmt`, plus `share_pct_fmt` with `--pct`; CSV columns are unchanged.
- On Python 3.9, the reference failed to parse a short fractional timestamp ending in
  `.5Z`, while the package parsed it. The shared baseline uses six fractional digits.
  This observation does not claim a maintainer decision on compatibility.
- Reference CSV watch repeats the header; the package emits it once. This is an
  intentional port change documented in CHANGELOG.md.
- Pretty watch interruption (historical, now resolved): the package omitted the
  reference's `Stopped.` line. It now restores that line after terminal cleanup,
  as requested by the maintainer.

Independent verification on Python 3.9 reused the unchanged test baseline:

- `ruff check .`: passed.
- `python -m pytest -q`: 42 passed.
- Controlled reference runner: 21 passed (19 shared cases and two difference probes).

These commands used an existing temporary development environment; the harness remains
outside the permanent suite. No real-data CLI verification, Linux, Python 3.13 or CI
matrix run was performed for this test-only increment. Documentation progress changes
no executable files and reuses the checks above. Keep the local reference in place as
requested; it has not been deleted. These baseline-only results precede the R01 evidence
below and do not establish complete parity.

R01 was implemented, independently verified and committed as `1c58abd`. Five synthetic
regressions were added: four Claude/Codex stale-child or stale-ancestor tree cases and
one malformed stale Codex header case. The four tree assertions failed before the fix;
the header case separately reproduced an AttributeError before its boundary guard.
Collection now preserves tree links before filtering, then reads related stale members
of active trees, retaining lifetime costs/tokens, root titles and full spans, including
stale descendants. Unrelated stale activity reads remain skipped; Codex reads their
headers for topology. Tests also verify selected-provider isolation. Header validation
guards this newly exposed boundary only; R06 index and tail failures remain pending.

Independent verification of the final R01 code on Python 3.9:

- `ruff check .`: passed.
- `python -m pytest -q`: 47 passed.
- Temporary controlled reference comparison: all four R01 tree cases passed.
- Real-data `python -m agburn -n 5` and `python -m agburn -n 5 -f json`: passed.
- Claude and Codex JSON runs with `--since` and `-n 5`: passed accounting checks.
  With the same pricing snapshot, full-metadata and window-filtered collection agreed
  for active trees on IDs, main/child costs, child counts, tokens, titles and spans.

Successful private real-data checks supersede the earlier sandbox failures for R01 only;
no private output is recorded here. The R01 progress update changed no executable files
and reused the independent checks above. Linux, Python 3.13 and CI remain unrun.

R17 was implemented, independently verified and committed as `d758367`. Fourteen permanent
synthetic cases cover exact JSON/JSONL keys and values, populated and missing values,
percentage presence, UTC/local-time display and unchanged CSV columns. Before the fix, twelve
JSON/JSONL cases failed on missing display fields while both CSV cases passed. The suite
remains self-contained and does not depend on the local reference script.

Independent verification of the unchanged R17 code on Python 3.9:

- `ruff check .`: passed.
- `python -m pytest -q`: 61 passed.
- Controlled reference comparison: 12 parameter cases passed, covering 36 provider
  comparisons across all three agents, JSON/JSONL/CSV, populated/missing values and
  percentages on/off. JSONL rows match the reference JSON contract.
- Real-data `python -m agburn -n 5` and `python -m agburn -n 5 -f json`: passed.
- Real-data Claude JSON and Codex JSONL with `--pct`, plus all-agent CSV: passed
  display/share-field checks and confirmed no extra CSV columns. Output remains private.

This progress-only update changes no executable files and reuses the independent checks
above. Remaining matrix cases, Linux, Python 3.13, CI and final parity review keep P00
open. Keep the local reference until that gate passes; no Rust work has begun.

The metadata/tree increment adds 19 permanent synthetic cases in
`tests/test_reference_metadata.py`. These cover Codex missing/empty index and latest-title
fallbacks, Antigravity annotation/database swarm/CLI/brain precedence and untitled fallback,
injected filesystem birthtime and mtime-only spans, and deep Codex and missing-root trees.
All 19 cases compare complete JSON rows with the reference under controlled home, clock,
subprocess and filesystem-stat inputs; permanent assertions require no reference script.

The maintainer resolved a newly observed translation difference: an explicitly empty Codex
index title stays `""`, including when it clears an earlier title. Missing index titles
still display `(untitled)`. Two regressions failed before the title fix. Independent review
then exposed unhashable IDs on the new empty-title assignment; two list/dict-ID regressions
failed before a nonempty-string-ID guard was added to that path. This narrow guard does
not close the broader R06 malformed-index or tail findings.
The empty-title fix and its narrow ID guard were committed as `36a70cb`.

Independent verification of the final metadata/tree increment on Python 3.9:

- `ruff check .`: passed.
- `python -m pytest -q`: 80 passed.
- Controlled reference comparison: all 19 complete JSON comparisons passed.
- Real-data `python -m agburn -n 5`, `python -m agburn -n 5 -f json` and
  `python -m agburn -a codex -n 5 -f json`: passed; titles were strings and Codex
  selection contained only Codex rows. Private values are omitted.

This progress-only update changes no executable files and reuses those independently
verified results. The watch interruption evidence below supersedes the pending cleanup
coverage for that path. Formatting boundaries, Unicode variants, timestamp offsets/ties/DST,
recoverable watch errors and date rollover, Linux, Python 3.13, CI and final parity review
remain pending. The local reference remains untouched and no rewrite has begun.

The pretty-watch interruption fix restores exactly one `Stopped.` line after alternate-screen
cleanup and exits successfully, for both TTY and non-TTY output. Five new permanent synthetic
cases cover both terminal modes, CSV/JSONL interruption and cleanup on an unexpected exception.
The two pretty interruption cases failed before the fix because the stop line was absent.
Structured streams retain their existing schemas and CSV header-once behavior; unexpected
exceptions still restore the terminal without printing `Stopped.`. A one-shot pretty assertion
also confirms that output remains unchanged. The tests use no sleeps, real home or network,
and require no reference script.

Independent verification of the unchanged interruption fix on Python 3.9:

- `ruff check .`: passed.
- `python -m pytest -q`: 85 passed.
- Controlled reference comparison: both TTY and non-TTY pretty interruption outputs matched
  exactly, including cleanup before the stop line.
- Real-data `python -m agburn -n 5` and `python -m agburn -n 5 -f json`: passed.
- Real-data non-TTY Codex pretty watch, interrupted through an injected sleep after its first
  refresh: passed; exit status 0, no stderr and exactly one final `Stopped.` line.
  Private output is omitted.

This progress-only update changes no executable files and reuses those independently verified
results; no new tests were run for the documentation edit. The full P00 gate, Linux,
Python 3.13 and CI remain open. Keep the local reference until the gate passes; no Rust work
has begun.

The pretty-watch interruption fix above was committed as `6b50411`.

The cost-display increment adds eleven permanent synthetic cases in
`tests/test_reference_cost_rounding.py`. The maintainer approved six-decimal normalization
(`0.0049999` becomes `0.005`), followed by pretty costs with up to three decimal places
and at least two: `$0.005` and `$12.50`. This is an intentional exception to the reference's
two-decimal pretty costs. JSON, JSONL and CSV retain their existing six-decimal numeric
rounding. Accounting amounts and share denominators remain unchanged.

Five new three-decimal assertions failed against the two-decimal implementation before
the final change. The eleven cases cover root, child and total costs, normalization before
display rounding, ordinary amounts, zero, negative amounts and all structured formats.

Independent verification of the unchanged final cost-display code on Python 3.9:

- `ruff check .`: passed.
- `python -m pytest -q`: 96 passed.
- Retained controlled reference runner: eleven passed, comprising eight approved pretty
  exception probes and three structured-format equality comparisons. The pretty probes
  record the intentional differences; they do not claim byte-for-byte cost-display parity.
- Real-data `python -m agburn -n 5`: passed; all TOTAL, MAIN and CHILD cells used two or
  three decimal places.
- Real-data `python -m agburn -n 5 -f json`: passed six-decimal cost-rounding checks.
  Private output is omitted.

This progress-only update changes no executable files and reuses those independently
verified results; no new tests were run for the documentation edit. Other formatting
boundaries, empty outputs, Unicode variants, timestamp offsets/ties/DST, recoverable watch
errors and date rollover remain pending. The short fractional timestamp parsing difference
still awaits a maintainer decision. Linux, Python 3.13, CI and final parity review keep
P00 open. The local reference remains untouched and no Rust work has begun.

The cost-display increment above was committed as `8781b4e`.

The rendering/time-boundary increment adds 33 self-contained synthetic cases in
`tests/test_reference_boundaries.py`, with no runtime changes. These cover duration/token
display thresholds, empty outputs in all four formats with percentages on/off, Unicode
titles, multiline structured-title round trips, exact --since/--today/--now cutoff inclusion
and chronological ordering across timestamp offsets.

Independent verification of the final tests on Python 3.9:

- `ruff check .`: passed.
- `python -m pytest -q`: 129 passed.
- Controlled reference replay: 33 parameter cases passed across 41 CLI comparisons.
  Forty comparisons matched exact pretty output or parsed JSON/CSV values; JSONL used
  reference JSON row semantics. One preserved the documented chronological-order improvement:
  the package orders offset timestamps by instant, while the reference orders strings.
- Real-data CLI runs were skipped because this increment changes tests only.

This progress-only update changes no executable files and reuses those independently
verified results; no new tests were run for this documentation edit. Watch recovery and
the fixed --now anchor, timestamp ties, DST/rollover, remaining tree/cycle and malformed-provider
cases remain pending. The short fractional `.5Z` parsing difference still awaits a maintainer
decision. Full P00, Linux, Python 3.13, CI and final parity review remain open. The local
reference remains untouched and no Rust work has begun.

The rendering/time-boundary increment above was committed as `758c1c5`.

The watch recovery/anchor increment adds nine self-contained synthetic cases in
`tests/test_reference_watch.py`, with no runtime changes. Pretty, CSV and JSONL recover
from PricingError before the first success and after a successful refresh. The cases
verify stderr diagnostics, successful snapshots, CSV header once despite errors and a
fixed --now launch cutoff while an injected clock advances. They use no sleeps, real
home, network or reference-script dependency.

Independent verification of the final tests on Python 3.9:

- `ruff check .`: passed.
- `python -m pytest -q`: 138 passed.
- Controlled reference replay: nine scenarios passed. Successful snapshot rows match;
  the fixed launch anchor agrees, including exact pretty output. Documented differences
  remain explicit: reference pricing errors silently emit empty snapshots, while the
  package reports stderr and omits those snapshots; only the reference repeats CSV headers.
- Real-data CLI runs were skipped because this increment changes tests only.

This progress-only update changes no executable files and reuses those independently
verified results; no new tests were run for this documentation edit. Timestamp ties,
remaining tree/cycle and provider-format variants, and DST/--today rollover comparison
with known R10/R11 behavior remain pending. The short fractional `.5Z` parsing decision,
full P00, Linux, Python 3.13, CI and final parity review remain open. The local reference
remains untouched and no Rust work has begun.

The R06 Codex tail increment adds 18 self-contained synthetic cases in
`tests/test_codex_tail.py`. Four malformed-payload cases raised AttributeError before
the fix. Tail scanning now skips malformed fallback payloads, retains earlier valid
activity, accepts valid top-level timestamps even with malformed payloads, and preserves
object-payload timestamp fallback. Later valid records survive; complete all-agent JSON
remains unchanged, including parent rollups, costs, tokens, titles and other-agent rows.
This closes only the tail gap: broader R06 index and Claude title validation, and R12's
long-record limitation, remain pending.

Independent verification of the unchanged final tail fix on Python 3.9:

- `ruff check .`: passed.
- `python -m pytest -q`: 156 passed.
- Controlled reference replay: 16 complete all-agent JSON comparisons passed.
- Real-data `python -m agburn -n 5`, `python -m agburn -n 5 -f json` and
  `python -m agburn -a codex -n 5 -f json`: passed with successful exits and title,
  agent and cost invariants checked. Private output is omitted.

The finite remainder audit also matched seven scenarios: legacy/deep and missing-root
Claude trees, Claude and Codex cycles, both DST transitions and --today watch rollover.
Three provider-format probes matched: Claude content-block fallback, nested Codex parents
and malformed Antigravity annotation fallback. The additional malformed Codex tail probe
exposed the translation gap fixed above. These comparisons record shared behavior;
they do not fix R04, R10 or R11 or approve those defects as desired semantics.

The maintainer explicitly approved deterministic ID ordering for tied timestamps.
Across six hash seeds, reference tie order varied while the package stayed in descending
ID order; no sorting code changed. Permanent tie and legacy/deep Claude regressions remain
pending, along with remaining malformed-provider verification; index-ID evidence follows.

This progress-only update changes no executable files and reuses the independently
verified results above; no new tests were run for this documentation edit. The short
fractional `.5Z` parsing decision, full P00, Linux, Python 3.13, CI and final parity review
remain open. The local reference remains untouched and no Rust work has begun.

The tail fix above was committed as `cd42784`.

The R06 index-ID increment adds 15 synthetic cases in `tests/test_codex_index.py`.
Five initial CLI cases failed on unhashable list/object IDs; five provider cases then
failed because invalid hashable IDs entered title metadata. Every index title assignment
now requires a nonempty, nonblank string ID. Later valid records, other-agent rows and
explicitly empty title overwrite remain intact; missing/empty indexes retain `(untitled)`.
This closes the index-ID crash gap only. Broader R06 title-value validation remains;
shared reference/package quirks are not approved desired behavior.

Independent verification of the unchanged final index-ID fix on Python 3.9:

- `ruff check .`: passed.
- `python -m pytest -q`: 171 passed.
- Controlled reference replay: 30 complete JSON comparisons passed across all-agent,
  Codex-only and time-window reports, including empty-title overwrite and index fallback.
- Real-data `python -m agburn -n 5`, `python -m agburn -n 5 -f json` and Codex JSON
  with `--since` set to the current date: passed with successful exits, valid string IDs
  and agent isolation checked. Private output is omitted.

This progress-only update changes no executable files and reuses those independently
verified results; no new tests were run for this documentation edit. The final-contract
increment below supplies the permanent tie and legacy/deep Claude regressions.

The index-ID fix above was committed as `b1e2a70`.

The final-contract increment adds five self-contained cases in
`tests/test_reference_final_contracts.py`, with no runtime changes. Forward and reversed
pricing input preserve approved descending-ID tie ordering, the two-row limit and exact
42.9%/57.1% shares. Legacy Claude custom-title, AI-title and missing-root cases verify
complete JSON, including deep descendants, snapshot timestamps, malformed-line recovery,
titles, lifetime costs, tokens and spans. Permanent tests require no reference script.

Independent verification of the unchanged tests on Python 3.9:

- `ruff check .`: passed.
- `python -m pytest -q`: 176 passed.
- Controlled reference replay: five probes passed, comprising three complete legacy-tree
  JSON equalities and two approved tie exceptions. Reference tie ordering varies by hash
  seed; deterministic package ordering is intentional.
- Real-data CLI runs were skipped for this test-only increment; the unchanged runtime
  retains the independently verified real-data evidence for `b1e2a70` above.

The valid-input matrix and identified Codex tail/index-ID translation gaps now have
coverage, subject to final independent review and verification of the covered matrix.
P00 still requires the `.5Z` parsing decision, that final review and the four-way OS/Python
CI run. Remaining provider-type cases must be checked for translation differences;
known shared validation defects are not unresolved translation gaps or approved behavior.
This does not claim complete parity or fixes for all R02–R16 findings. This progress-only
edit changes no executable files and reuses the checks above; no new test run is claimed.
The local reference remains untouched, and no Rust work has begun.

The final-contract tests above were committed and pushed as `40859dd`.
The [CI run for that revision](https://github.com/edudar/agburn/actions/runs/46584196811)
completed: Ubuntu and macOS Python 3.9 passed; both Python 3.13 jobs failed in the
Antigravity test fixture. Its `Path.stat` replacement rejected `follow_symlinks`, which
Python 3.13 pathlib supplies. The narrow test-only fix forwards positional and keyword
arguments to `controlled_stat`, which forwards them to the original `os.stat`.
All ten Antigravity title/span cases remain enabled; runtime behavior is unchanged.

Independent verification of the unchanged fixture fix on Python 3.9:

- `ruff check .`: passed.
- `python -m pytest -q`: 176 passed.
- Controlled metadata reference replay: 19 complete JSON comparisons passed.
- A real temporary-file/symlink probe reproduced the original keyword failure and
  verified default, `follow_symlinks=True` and `follow_symlinks=False` forwarding after
  the fix, preserving non-database stat behavior.
- Real-data CLI runs were skipped because this increment changes tests only.

This progress-only edit changes no executable files and reuses those independently
verified results; no new tests were run for the documentation edit. A new pushed
four-way CI run must pass before that gate closes; Python 3.13 success is not claimed.
The `.5Z` decision, final parity review and other P00 gates remain pending.
The local reference remains untouched, and no Rust work has begun.

The fixture fix was committed and pushed as `7d41804d6011b89729824f163827df5bd1f1fe30`.
The [CI run for that revision](https://github.com/edudar/agburn/actions/runs/46595101333)
completed successfully. Ruff and pytest passed in all four jobs: Ubuntu 24.04 and
macOS, each with Python 3.9 and 3.13. This supersedes the pending Python 3.13/four-way
CI result above while retaining the earlier failure as historical evidence.

This documentation-only update changes no source or test code and reuses the verified
CI results and local checks above; no new tests were run for this edit. P00 remains
open for the `.5Z` decision and final matrix/provider-type review. Four-way CI success
does not establish complete parity or fixes for all R02–R16 findings.
The local reference remains untouched, and no Rust work has begun.

### P00 closeout

P00 is complete for the covered translation matrix. Existing independent per-item reviews
and controlled reference comparisons verify the matrix above; permanent expectations are
synthetic and self-contained. R01, R17, empty-title overwrite, `Stopped.` and Codex
malformed-tail/index-ID translation fixes are independently verified.
Intentional exceptions remain explicit: chronological ordering by instant, deterministic
ID ties, CSV watch header once, pricing-error diagnostics with failed snapshots omitted,
and approved pretty costs with up to three decimals and at least two. Structured costs
retain six-decimal normalization. Existing documented `.5Z` fraction normalization is
retained as Python 3.9 compatibility behavior under the direction to preserve intentional
port fixes; this does not claim a separate explicit maintainer answer on that timestamp.
Remaining provider-type concerns are known R06 validation targets. R02–R16 remain Rust
correctness/regression targets; completion does not certify the full input space or fix
all readiness findings.

This closeout reuses `ruff check .` and `python -m pytest -q` (176 passed) on Python 3.9,
the four-way green CI at `7d41804` linked above, and the subsequent
[docs-only green CI at `eb4a354`](https://github.com/edudar/agburn/actions/runs/46595479914).
Real-data CLI/invariant evidence at the last production change, `b1e2a70`, remains valid;
subsequent changes affected tests and documentation only. No new tests, lint, reference
reviews or real-data runs were performed for this documentation-only closeout.
The local ai_usage.sh remains untouched and outside Git; retain it and Python during
migration. Milestone 1, the Rust foundation, is next. The overall plan remains in progress.

## Rust implementation and distribution action plan

### Milestone 1: Rust foundation progress

The Cargo bootstrap exposes `--help` (`-h`) and `--version`; unsupported arguments fail
with guidance. Python remains the primary installed command and behavioral reference.
Rust 1.100.1 is pinned as both toolchain and MSRV, with Cargo.lock retained. This increment
uses only the standard library; JSON, date and SQLite crates await implemented paths.
README records native linker/build-tool requirements and deferred bundled SQLite evaluation.
AGENTS.md now includes Rust guidance, and CI adds Ubuntu/macOS Rust jobs alongside the
unchanged four Python jobs. Providers, reporting and native distribution remain future work.

Five process-level behavioral tests failed against a compiling stub before implementation.
Independent verification of the final executable files passed `cargo fmt --check`,
`cargo clippy --offline --locked --all-targets -- -D warnings`,
`cargo test --offline --locked` (5 passed), `ruff check .` and Python 3.9
`python -m pytest -q` (176 passed). Manual Cargo help/version runs passed, reporting 0.1.0.
The new two-job Rust CI matrix remains pending until push; no remote Rust CI success is
claimed. Real-data CLI checks were unnecessary because no reporting paths changed.
This progress-only update changes no executable files and reuses those independent checks;
no new tests were run. The local reference remains untouched and Python remains available.
Milestone 2, CLI/output contracts and synthetic fixtures, is next.

The [milestone 1 CI run](https://github.com/edudar/agburn/actions/runs/46711145551)
completed successfully in all six jobs, including both Rust targets and the four Python
OS/version combinations. This supersedes the pending Rust CI result above.

### Milestone 2 progress

The CLI/output contracts below and portable synthetic compatibility fixture are complete.
The existing public CLI rollup test now loads the fixture's normalized pricing sessions
and compares every expected JSON field for all three agents. Existing synthetic home,
clock, timezone and filesystem isolation remain in place; no runtime paths changed.

Independent verification passed `ruff check .`, Python 3.9 `python -m pytest -q`
(176 passed) and the diff check. Existing milestone 1 Rust formatting, Clippy and five
process-level test results are reused because Rust source, manifests and dependencies
are unchanged. Real-data CLI runs were unnecessary for this test/data/documentation
increment. The fixture establishes the documented compatibility case only; known
correctness targets remain separate migration acceptance requirements.

The maintainer explicitly approved `serde_json = "=1.0.154"` for the upcoming pricing
parser. This records the dependency decision only; no dependency is added in this item.
This progress-only update changes no executable files and reuses the independent checks
above; no new test run is claimed. Python remains available and Rust reporting remains
unimplemented. Milestone 3 pricing work is next.

### Milestone 3 progress

The first R07 Rust increment extracts session objects from a raw array or exactly one
`session`, `sessions` or `data` envelope key, preserving their fields for later validation.
Empty arrays succeed; missing/wrong-shaped lists, non-object entries, competing envelope
keys, malformed JSON and trailing output fail explicitly. Leading complete bracketed
INFO/WARN/DEBUG/TRACE log lines are tolerated; arbitrary text is rejected. Repeated copies
of the same JSON key retain serde_json's last-value behavior. Envelope metadata is ignored.

The approved pinned serde_json dependency and generated Cargo.lock are included. README
records build/license requirements; CI fetches locked crates before offline checks.
A preserved-fields assertion failed against the compiling stub before implementation.
Independent verification passed `cargo fmt --check`,
`cargo clippy --offline --locked --all-targets -- -D warnings`,
`cargo test --offline --locked` (13 passed), `ruff check .` and Python 3.9
`python -m pytest -q` (176 passed). Real-data checks were skipped because Rust reporting
is not connected. This progress-only update changes no executable files and reuses those
checks; no new tests were run. Numeric/schema validation and command/subprocess handling
are next; milestone 3 and R07's CLI error-path acceptance remain incomplete.

The R09 native numeric boundary now rejects invalid present cost and token fields with
the session index and field name. Costs accept finite numbers or numeric strings;
counts accept JSON integers or digit-only decimal strings within u64, preserving large
counts exactly. Decimal-point and exponent counts, including `1.0`, are rejected.
Missing and unknown fields remain unchanged; alias precedence, schema normalization
and token accounting are not implemented by this increment.

Both null-cost and null-count regressions failed before implementation. Independent
verification passed `cargo fmt --check`,
`cargo clippy --offline --locked --all-targets -- -D warnings`,
`cargo test --offline --locked` (20 integration tests), `ruff check .`, Python 3.9
`python -m pytest -q` (176 passed) and the diff check. Real-data checks were skipped
because native reporting is not connected. This progress-only update changes no
executable files and reuses those checks; no new test run is claimed. Reporting,
schema normalization and command/subprocess handling remain pending; this does not
close R09's CLI acceptance or milestone 3.

The R08 command-configuration increment adds a pure library API for program and argv.
By default it resolves native `ccusage` (`ccusage.exe` on Windows) beside an absolute
agburn executable path, preserving non-UTF-8 paths. Explicit `AGBURN_CCUSAGE` values
use Python POSIX shlex quoting with comments disabled, preserving empty arguments,
literal metacharacters and shlex's backslash/newline rules without shell expansion.
Empty commands, malformed quotes/escapes and NUL are actionable errors. Every configured
command appends `session --json`; this API neither reads the environment nor runs a process.

All six new configuration tests failed against the compiling stub before implementation.
Independent verification passed `cargo fmt --check`,
`cargo clippy --offline --locked --all-targets -- -D warnings`,
`cargo test --offline --locked` (26 integration tests), `ruff check .`, Python 3.9
`python -m pytest -q` (176 passed) and the diff check. Real-data runs were skipped
because native reporting is not connected; Windows/Linux execution remains unverified.
This progress-only update changes no executable files and reuses those independent
checks; no new test run is claimed. Subprocess errors and timeout handling are next.
This does not close R08's CLI acceptance or milestone 3.

The R08 process library executes configured argv directly with `DO_NOT_TRACK=1`, null
stdin and concurrent output capture. It reports spawn/nonzero errors with bounded lossy
stderr, validates successful UTF-8 through the pricing parser, and applies an explicit
timeout to execution/capture. Timeout tests verify direct-child termination and reaping.
Descendant-held pipes may keep detached reader threads alive; OS kill failures explicitly
report that the child may remain running/unreaped, without blocking on cleanup.

Independent verification passed `cargo fmt --check`,
`cargo clippy --offline --locked --all-targets -- -D warnings`,
`cargo test --offline --locked` (33 integration tests), `ruff check .`, Python 3.9
`python -m pytest -q` (176 passed) and the diff check. Real-data runs were skipped because
native reporting is unconnected; Linux/Windows execution remains unverified. This
progress-only update changes no executable files and reuses those checks. Milestone 3
library paths are ready for integration; CLI acceptance remains open. Milestone 4 timestamp
work awaits maintainer approval of chrono; this increment adds no dependencies.

### Milestone 4 progress

The pure timestamp parser uses approved pinned `chrono` 0.4.45 with only `std` enabled.
The approved `clock` feature is deferred until a local-timezone path needs it. The parser
accepts provider ISO calendar dates, `T`/space-separated hour/minute/second precision,
UTC `Z`, numeric `+/-HH:MM[:SS]` offsets and naive UTC. It trims outer whitespace,
normalizes/truncates fractions to microseconds, preserves explicit offsets and compares
values by instant. Invalid calendar/time values and leap seconds return `None`.
Fractional timezone offsets and exotic non-provider forms are outside this increment;
provider readers will validate absent/non-string fields before calling the string API.
README records dependency licenses and unchanged native build requirements.

A valid-offset regression failed against the compiling stub before implementation.
Independent verification passed `cargo fmt --check`,
`cargo clippy --offline --locked --all-targets -- -D warnings`,
`cargo test --offline --locked` (39 integration tests), `ruff check .`, Python 3.9
`python -m pytest -q` (176 passed) and the diff check. Real-data runs were skipped because
native reporting is unconnected; Linux/Windows execution remains unverified. This
progress-only update changes no executable files and reuses those independent results;
no new test run is claimed. Shared metadata and agent-scoped aggregation are next.
Milestone 4 remains incomplete; native reporting and CLI acceptance remain open.

The R02 metadata foundation uses agent-qualified session keys, isolating titles, spans
and parent links across all three supported agents. Records preserve absent fields,
replace provided titles (including explicit empty strings) and parents, and merge the
earliest start/latest update by instant. Iterative root resolution handles deep chains,
missing roots and self-links. Cycles and their descendants resolve to the smallest ID
within the cycle, independently of insertion or traversal order, within the same agent.

Independent verification passed `cargo fmt --check`,
`cargo clippy --offline --locked --all-targets -- -D warnings`,
`cargo test --offline --locked` (45 integration tests), `ruff check .`, Python 3.9
`python -m pytest -q` (176 passed) and the diff check. Real-data runs were skipped because
native reporting is unconnected; Linux/Windows execution remains unverified. This
progress-only update changes no executable files and reuses those independent checks;
no new test run is claimed. Agent-scoped cost/token aggregation remains pending, so this
does not close R02's accounting acceptance or milestone 4.

The R03 unified pricing boundary produces typed records with validated agent-qualified
IDs, excluding unsupported string agents and retaining duplicates for later aggregation.
All supported agents keep uncached input and cache reads separate; cache writes add to
input with checked u64 arithmetic, and output already includes reasoning. Shared numeric
validation preserves exact counts and finite, unrounded costs. First-present cost and
cache aliases win, including explicit zero; absent numeric fields default to zero.

Independent verification passed `cargo fmt --check`,
`cargo clippy --offline --locked --all-targets -- -D warnings`,
`cargo test --offline --locked` (54 integration tests), `ruff check .`, Python 3.9
`python -m pytest -q` (176 passed) and the diff check. Real-data runs were skipped because
native reporting is unconnected; Linux/Windows execution remains unverified. This
progress-only update changes no executable files and reuses those independent checks;
no new test run is claimed. Rollup is next; R03 CLI acceptance awaits integration and
milestone 4 remains incomplete.

The R02 native accounting rollup isolates agents, keeps the first price per qualified key
and folds lifetime trees, including missing roots, self-links and cycles. Root titles
preserve explicit empty strings; checked integer counts and finite cost sums reject overflow.
Independent verification passed `cargo fmt --check`,
`cargo clippy --offline --locked --all-targets -- -D warnings`,
`cargo test --offline --locked` (64 integration tests), `ruff check .`, Python 3.9
`python -m pytest -q` (176 passed) and the diff check. Real-data runs were skipped because
native reporting is unconnected. This progress-only edit changes no executable files and
reuses those checks; no new test run is claimed. R02 native accounting is verified;
tree timestamps, final activity sorting, shares and CLI integration remain pending.

### Milestone 2 CLI/output contracts

These are migration acceptance contracts, not claims that Rust reporting is implemented.
The Rust prototype still exposes only help/version. Python's verified P00 suite supplies
compatibility cases; the [R02–R17 findings](#verified-findings) remain correctness targets.
In particular, [R02](#r02--p0-different-agents-with-the-same-id-share-one-accounting-row),
[R03](#r03--p0-unified-codex-input-tokens-are-reduced-twice),
[R04](#r04--p0-nested-codex-parent-metadata-is-ignored),
[R10](#r10--p1---today-uses-the-wrong-midnight-offset-on-dst-transition-days) and
[R11](#r11--p1---today---watch-never-advances-to-the-next-day) require intended fixes;
matching a compatibility fixture does not satisfy those targets.

- CLI: retain `-h/--help`, `--version`, `-n/--limit`, `-a/--agent`,
  `-p/--pct/--percent`, `-f/--format/--output`, `-w/--watch` and `-i/--interval`.
  Agents are `all` (default), `claude`, `codex` and `antigravity`; formats are `pretty`
  (default), `csv`, `json` and `jsonl`. The default limit is 15 without a window and
  unlimited with one; an explicit positive limit overrides either. Interval defaults
  to 60 seconds and must be positive. Percentages require a specific agent.
- Time windows: `--today`, `--since YYYY-MM-DD` and `--now` are mutually exclusive and select
  by latest tree activity, including exact cutoff equality. `--since` uses local date
  midnight; `--today` resolves local midnight with timezone rules and advances each
  watch refresh. `--now` stays anchored to launch. Sort by descending activity instant,
  then descending ID for ties. Apply the limit before calculating displayed shares.
- Watch: reject JSON arrays; CSV and JSONL are repeated snapshots, not incremental usage.
  Emit the CSV header once, omit failed pricing snapshots and diagnose them on stderr.
  Restore terminal state on exit; pretty interruption ends with `Stopped.`.
- Native exit targets: argparse-compatible invalid arguments return 2; process/report
  errors return 1 with an actionable stderr diagnostic; interruption returns 0.
  These targets do not imply that all Python error paths already handle them.
- Accounting: preserve lifetime full-tree costs and tokens even when selecting by a
  time window. Keep agents isolated, count each priced session once and retain nested
  parent relationships. Shares use displayed total cost, falling back to displayed token
  totals when costs are zero, and zero when both are zero.
- Default unified Codex pricing: `inputTokens` is uncached input, cache writes add to
  displayed input, and cache reads remain separate. Output already includes reasoning;
  never add reasoning a second time. Alternate report schemas need explicit normalization.
  The shared legacy `usage` fixture's mixed cache/reasoning values are not this contract.
- Costs: normalize structured values to six decimal places; pretty dollars show up to
  three decimal places with at least two. Preserve approved P00 display boundaries.
- JSON is an array; JSONL emits the same row objects one per line. Exact required keys:
  `agent`, `id`, `short_id`, `started`, `updated`, `started_fmt`, `updated_fmt`,
  `duration_seconds`, `duration_fmt`, `total_cost`, `main_cost`, `child_cost`, `kids`,
  `input_tokens`, `cache_tokens`, `output_tokens`, `cache_pct`, `cache_pct_fmt`, `title`.
  Only `--pct` adds the pair `share_pct`, `share_pct_fmt`. Missing timestamps are `""`,
  missing duration/cache percentage are null, and missing display cells are `"-"`.
  Timestamps are machine-readable ISO strings with local offsets; display timestamps use
  local time. Keep raw values distinct from formatted cells; retain structured titles.
- CSV preserves this order: `agent,id,started,updated,duration_seconds,total_cost,`
  `main_cost,child_cost,kids,input_tokens,cache_tokens,output_tokens,cache_pct,title`.
  With percentages insert only `share_pct` between `child_cost` and `kids`; preserve
  quoting and empty-output headers. Empty JSON is `[]`; empty JSONL emits no records.

The portable [compatibility fixture](../../tests/fixtures/migration_compatibility.json)
contains the normalized P00 three-agent pricing input and complete expected JSON rows
without percentages. `tests/test_reference_baseline.py` runs the public Python CLI against
it with synthetic `fake_home` metadata, UTC, a fixed 2026-11-30 12:00 clock and file mtimes.
It removes the Antigravity database to isolate unportable birthtime, supplies an ASCII
annotation title and preserves pricing input order, duplicates and the unsupported agent.
Its Codex case deliberately has no cache reads or separate reasoning; it proves this
verified compatibility case, not the default unified cache schema. Port these assertions
as Rust paths open; retain separate regressions for the intended fixes above. Pricing
command overrides and bundled-helper resolution remain future milestone 3 work.
That pricing boundary must invoke the native helper with `DO_NOT_TRACK=1`, following
[upstream's telemetry opt-out](https://github.com/ccusage/ccusage/blob/main/README.md#telemetry),
to preserve privacy. Fetch executables only at install time, never while reporting.

Reimplement agburn in Rust. This replaces the planned Python 3.15 upgrade and interpreter
bundling. The maintainer wants Rust exposure as well as straightforward native delivery.
Keep the existing Python implementation as a behavioral reference during migration;
its known defects are regression targets, not behavior to preserve. Findings above cite
that implementation and remain the acceptance checklist for the replacement.

Ship a native agburn executable and a pinned native ccusage executable per supported
platform. Users must not install Rust, Python or ccusage separately. Replace runtime bunx
fetching with installed code; preserve AGBURN_CCUSAGE as an explicit override. Reporting
must not download or upgrade executables. Keep ccusage integration behind a subprocess
boundary; integrating its internal Rust APIs is outside this migration.

Use small modules for CLI parsing, metadata readers, pricing, aggregation and rendering.
Select minimal maintained crates for argument parsing, JSON, dates and SQLite; pin the
Rust toolchain/MSRV and commit Cargo.lock. Evaluate rusqlite with bundled SQLite so users
need no separate SQLite install. Record native build/link dependencies and license notices.
Update the Python-specific parts of AGENTS.md in the first migration change, retaining
its design, privacy, test-first, review and commit rules as the single source of guidance.

Deliver channels in this order, reusing the same tested native payloads:

| Order | Channel | Work required |
| --- | --- | --- |
| 1 | npm + Bun | Publish a command package and matching native platform packages; test both global installs without relying on postinstall downloads. |
| 1 | pip | Publish platform wheels carrying the native executables; the installed command must run independently of the installing Python. |
| 2 | Custom installers | Add sh for macOS/Linux and PowerShell for Windows; install versioned payloads and a user-local command. |
| 3 | Custom Homebrew tap | Choose formula or cask after native builds work; leave upgrades/removal under Brew's control. |

Initial targets: macOS arm64/x64, Windows x64 and Linux x64/arm64. Prove the link strategy
and minimum OS/libc versions for both executables; validate Ubuntu LTS, Debian stable and
an enterprise RPM baseline. Treat musl as a separate target. Establish Windows provider
paths, terminal handling and CI before advertising support. Measure artifact size/startup.

npm/Bun/pip installs require only their existing installer tooling. Standalone installers
must work without Python, Bun, Node or npm installed. Verify that pip's launcher does not
use the installing interpreter to run agburn. Provide versioned artifacts, checksums,
required signing/notarization, license notices and security updates for compiled crates
and ccusage. Scripts need version/directory selection, verification before activation,
atomic upgrades and documented removal. Preserve package-manager command ownership.

Gate every channel on clean-install, upgrade/uninstall, unrelated Python on PATH,
spaced/Unicode paths, all output formats, watch cleanup and native ccusage execution.
Keep fixtures synthetic and subprocess/clock inputs controlled. The foundation above covers
bootstrap builds only; reporting migration and native installer verification remain pending.

## Proposed commit sequence

Each item is a reviewable milestone, split into independently verified logical commits
within repository size limits. Each bug has its own failing regression and fix. Stop for
review after each logical change; this document does not authorize commits or publishing.

0. Complete the P00 Python parity gate above, including fixes, independent regression
   coverage and passing verification. Retain the local reference script outside Git
   during Rust migration. **Done** (`60edfe5`; four-way CI green at `7d41804`/`eb4a354`).
1. Establish Cargo project/toolchain, dependency choices, Rust CI and language-appropriate
   AGENTS.md guidance. Expose --help/--version immediately; retain the Python command.
   **Done** (`ae8d9eb`; all six CI jobs green at run `46711145551`).
2. Define the intended CLI/output contracts and synthetic fixtures from existing tests
   and R01–R17, using the verified Python parity suite as the migration baseline. Keep
   intended fixes separate from compatibility; port assertions as each Rust path opens.
   **Done** (`f96f0c2`; `serde_json = "=1.0.154"` approved).
3. Implement pricing command configuration, subprocess errors and envelope/numeric
   validation, covering R07–R09. Use a synthetic executable for integration tests.
   **Done (library)** (`234f920`, `2760afc`, `16bfd83`, `1763c2b`; CLI error-path
   acceptance awaits CLI integration in milestones 5–9).
4. Implement shared metadata, timestamps and agent-scoped aggregation. Address R02/R03
   and test deep trees, cycles, missing roots, duplicates, costs, tokens and shares.
   **Done (library)** (`62298c4`, `6373f83`, `4140977`, `9f44dfc`, `e4fea7d`, and
   selection/shares; CLI acceptance awaits CLI integration in milestones 5–9).
5. Implement Claude collection and JSON output as an exercisable end-to-end CLI
   increment. Preserve the P00 R01 regression coverage; cover R05/R06 file and record
   failures. **Done** (`a6e7b02`, `cccb9f3`, and CLI wiring in `src/main.rs`).
6. Add Codex collection, including validated nested parents, stale topology and
   long-tail timestamps (R01/R04/R05/R06/R12). Exercise agent filtering through the
   CLI. **Done** (`5def4ce` and Codex CLI wiring in `src/main.rs`).
7. Add Antigravity SQLite/title collection and all fallbacks, covering R13.
   **Done** (`11129ea`, `732c201`, and SQLite `trajectory_metadata_blob` + CLI wiring;
   Antigravity `STARTED` is documented as a filesystem `birthtime`/`mtime` estimate
   with no parent-link extraction).
8. Add pretty/CSV/JSONL output, exact schemas, escaping and formatting boundaries.
   Address R14/R15 with safe terminal output and intentional closed-pipe handling.
   **Done** (`96bab08` and CLI/BrokenPipe wiring in `src/main.rs`).
9. Complete selection, local-date cutoffs and watch behavior (R10/R11), including
   retries, CSV headers, fixed --now anchor, interruption and terminal restoration. Scope
   ccusage collection by agent with a validated report contract (R16). **Done**
   (`0f3d10b`, `2c6c51d`, `b04e08c` focused `ccusage <agent> session --json` R16 fix, and
   R16 `--source` scoping).
10. Validate Windows and real local data, reconcile usage totals, switch the primary
    command to Rust, and remove the superseded Python implementation. **Done**
    (`cd0b282` README/CHANGELOG cutover, real-data reconciliation on macOS against Python
    for `all`, `claude`, `codex`, and `antigravity` with `-n 5 -f json` plus all four
    formats and `--today`, `windows-latest` CI passing on `3285375`, and removal of
    `src/agburn/`, `tests/conftest.py`, `tests/test_*.py`, `pyproject.toml`, and the
    Python CI job).
11. Build native release artifacts and deliver npm/Bun/pip, one channel change at a time.
    Test installation, upgrades, removal, interpreter independence and helper resolution.
    **Done** (`299d8ae`, `4451003`, and `packaging/pip/` wheel builder + smoke tests; live
    registry publishing awaits a `v*` release tag).
12. Add sh and PowerShell installers separately, then the custom Homebrew tap. Document
    install prerequisites, supported targets, updates and pricing-data network access.
    **Done** (`84af1d0` and `packaging/homebrew/Formula/agburn.rb` + README docs; all 0–12
    milestones implemented and verified locally, with live release-tag publishing awaiting
    `v0.1.0`).

## Verification performed and remaining release gate

- Python 3.9.6 on macOS: Ruff 0.17.6 passed; pytest 8.4.2 reported 23 passed.
- A separate branch-coverage run also passed all 23 tests. Coverage instrumentation and
  development/build packages were installed in a temporary environment, not the project.
- Synthetic probes reproduced R01–R15. R16 was checked against local command construction
  and upstream command documentation. No regression tests were added in this review.
- `python -m build --no-isolation` built an sdist and a wheel from that sdist successfully.
  A fresh temporary wheel install passed console --help/--version, all four output formats
  with a synthetic ccusage executable, and module --version from outside the checkout.
- Real-data `python -m agburn -n 5` and its JSON variant were attempted. Both exited 1
  because the sandbox denied Bun cache access (EPERM); private session output is omitted.
  Real-data correctness remains unverified. The denied commands were not rerun unchanged.
- Linux and Python 3.13 were not executed locally; the existing CI defines all four
  OS/Python combinations. No CI success is claimed by this review.

The checks above describe the existing Python implementation only; they do not verify
Rust. During migration, keep applicable Python checks passing while that code remains.
Require cargo fmt --check, cargo clippy --all-targets -- -D warnings and cargo test for
Rust changes, plus native build and installation tests on every supported target.
Run the packaged CLI against real local agent files outside the restricted worker,
exercise each agent/flag/format, reconcile costs and tokens, and keep output private.
Earlier wheel smoke tests do not establish readiness of native Rust distribution.

[codex-unified]: https://github.com/ccusage/ccusage/blob/a856d6e14234f3b4faa57228b5b296decc2a515b/rust/adapters/codex/src/source.rs#L118
[codex-protocol]: https://github.com/openai/codex/blob/main/codex-rs/protocol/src/protocol.rs
[protobuf-text]: https://protobuf.dev/reference/protobuf/textformat-spec/#string-literals
[ccusage-readme]: https://github.com/ccusage/ccusage#supported-sources
[codex-token-semantics]: https://github.com/ccusage/ccusage/tree/main/rust/adapters/codex/src#readme
[ccusage-json]: https://ccusage.com/guide/json-output#unpriced-models
