# Interactive watch design

Status: proposed for review. [Parent #44](https://github.com/edudar-dev/agburn/issues/44)
tracks implementation, dependencies and acceptance. The [README](../../README.md)
describes the shipped CLI. This plan builds on #31 and applies only to interactive
pretty `--watch` with terminal input and output.

## One report, three views

Explorer answers “what is this session doing?”, Dashboard answers “where did the money
go?” and Table lets the user compare figures across sessions. All three draw from the
same last successful report. Navigation, sorting, resizing and changing views never
start collection. Keep existing pricing, window, limit, inclusion and privacy rules.
Preserve one-shot, piped and machine output, including noninteractive `--by-model`.

| Key | Action |
| --- | --- |
| `1` | Explorer, the initial view |
| `2` | Dashboard |
| `3` | Table |
| Up / Down | Select the previous or next session in the current list |
| Page Up / Down | Move one visible page, stopping at each boundary |
| Enter | Open full details for the selection or return to its list |
| Right | Open the selected parent's subagents in Explorer when available |
| Left / Esc | Return from subagents to their parent, or dismiss root details |
| `s` | Toggle root order between latest update and highest total |
| `m` | Toggle inline model rows in Table only |
| `r` | Refresh unless a collection is already running |
| `q` / Ctrl+C | Quit and restore the terminal |

Keep a fixed header with the active view, last successful refresh time and report
scope. Show the selected session count and combined root cost. Keep position separate
from refresh status. Put relevant key hints in the footer. Use a descending marker
only in the active sort header. Start with UPDATED. Apply ordering after selection
by window and limit. Sorting by TOTAL does not change report membership.

Track selection by agent and full session ID. Keep it visible across sort, refresh,
resize and view changes. If it disappears, select the nearest remaining position.
On an empty report, clear selection. Switching views from a child focuses its parent.
Show the visible range and total, including expanded lines in Table. Keep all lines
reachable even when one model group exceeds the viewport.

## Explorer

At 120 terminal columns and wider, put the inspector on the right. Below 120, put
it under the list. The same selected session drives both layouts. For example, at
wide widths a session with two subagents might look like this (abridged):

```text
  AGENT   SESSION             UPDATED ↓   DUR  KIDS    TOTAL   | Review changes
> codex   Review changes          14:35   32m    +2   $3.000   | codex   #abcd1234
  claude  Update help             14:20   12m     ·   $0.800   |
                                                               | Main       $2.000
                                                               | Child      $1.000
                                                               | Subagents     2 >
```

Keep one line per root. Prioritize title and total, then agent and update time.
Drop duration and child count first as width shrinks. Keep the subagent action
available in the inspector. Clip by terminal cell width and preserve numeric
alignment. On short screens keep a selectable row and use full details for overflow.

Group identity, main and child costs, child count, input, cache, output, cache hit
rate and start/update times with whitespace. Show the full title in details. Mark
updates within five minutes with a dot and a legend when space allows. This shows
recency only. The session may already have ended.

Show a single model by name without repeating totals. For several, show a descending
cost breakdown with proportional bars. Respect the existing unpriced, partial and
unattributed usage semantics. Never infer the model count from the child count.
Explorer needs no model switch. In Table, `--by-model` sets the initial inline state
and `m` changes it. Preserve that state when leaving Table and returning.

## Subagents

Keep KIDS compact. Right opens a list of the distinct non-root sessions contributing
to that count. Keep the parent title, child count, CHILD subtotal and root TOTAL in
the header. Use the same adaptive inspector and automatic model presentation. For
each child show its own identity, times, tokens, cost and share of CHILD. Show an
unavailable share if CHILD is zero. Do not offer drill-down on a leaf.

Retain individual contributions during aggregation for watch. Use the same session
keys, duplicate handling, resumed records and root resolution as the root report.
List deeper descendants once each with their own usage. Never add a descendant's
cost to both an intermediate child and its own row. Before display rounding:

- Distinct non-root contributing sessions equal KIDS.
- Their costs sum to CHILD. MAIN plus CHILD equals TOTAL.
- Dashboard and report totals count each selected root once.

Do not reapply the root limit to children. Keep parent selection, order and viewport
for return. Track a child by full key through refresh. If it vanishes, select the
nearest remaining child. If no children remain, return to the parent. If the parent
vanishes, return to the root list and apply its normal selection fallback.

## Dashboard and Table

Dashboard groups the entire selected report by agent. Show the window, root count,
total cost, per-agent amounts and proportions, and a compact session list. Scrolling
does not change the summary. Avoid division by zero when total cost is zero.

Table retains the dense comparison columns, optional SHARE and the single-model and
expanded model layouts. Keep pipe separators aligned in headers, sessions and model
lines in both states (#41). Full details remain available at narrow widths.

## Visual language

Use the lowercase agburn wordmark. Reserve terracotta for active controls, cursor
and status. Use the brand card's OKLCH hue of 35 degrees and these lightness targets
where the terminal supports them:

| Role | Light | Dark |
| --- | ---: | ---: |
| Background | 97.5% | 15% |
| Surface | 100% | 20% |
| Text | 22% | 93% |
| Accent | 45% | 76% |

Use a quiet selection tint plus a cursor. Keep the inspector free of horizontal
rules between fields. Right-align money over subtle segmented background bars.
Scale each against the largest total in the current list, including offscreen rows.
Use no fill when all values are zero. Keep the numbers legible without the bars.

Derive agent colors from canonical names independently of order and agent count.
The prototype uses 32-bit FNV-1a over trimmed lowercase UTF-8 names and hue
`(60 + hash % 310) % 360`. Adjust lightness for contrast, keeping the same hue across
themes. Apply colors consistently to names, totals and breakdowns. Hues can collide.
Retain names, numeric amounts and selection markers in limited-color and monochrome
terminals. Reset styling on exit.

## Refresh and failure

During initial, manual and scheduled collection show `Refreshing` at upper left with
a fixed-width animated indicator. Keep controls responsive without keyboard input.
Animation advances independently of collection and never moves the list.

| State | Content |
| --- | --- |
| First report pending | Loading message, no totals or empty claim |
| First attempt failed | Actionable error and retry hint |
| Successful, no roots | Empty message for the selected window |
| Refresh pending | Last good report and its timestamp, still navigable |
| Later attempt failed | Retain that report, identify failure and allow retry |
| Success | Stop animation, clear errors and reconcile selection |

## Delivery and verification

Each numbered issue owns its acceptance criteria. Deliver these increments in order
within each dependency chain. Split commits at independently verifiable boundaries.

1. P1 #39 refresh feedback and #40 startup measurements. P2 #41 Table alignment.
   These can proceed independently. Measure #40 before optimizing.
2. P1 #45 selection, then P2 #42 sort marker and #43 viewport feedback.
   Independently, P1 #46 retains child contributions and proves reconciliation.
3. P1 #47 introduces Explorer and Table after #39 and #41–#43 with #45.
4. After #47, P2 #48 terracotta rendering, P1 #49 automatic model details and
   P1 #50 Dashboard. Apply shared styling to each new view.
5. P1 #51 connects #46 and #49 for subagent navigation.

Use synthetic reports and controlled clocks for transitions. Cover 60, 80, 119, 120
and 160 columns, short heights, wide text, both themes, monochrome, more than three
agents, zero costs and missing metadata. Exercise slow and failed refreshes, retry,
model expansion, selection loss, paging, resize and terminal restoration.

Follow [AGENTS.md](../../AGENTS.md) for implementation checks and documentation.
Compare real reports across views, reconcile costs and repeat the five-second
first-report measurement from #40 on the finished design. Check ordinary, piped and
machine output separately. Keep private data out of verification evidence.

The first iteration uses runtime view selection. A startup view flag, a saved
preference, mouse support and historical charts remain outside this plan.
