# Working on agburn

Instructions for every coding agent and every contributor in this repository. Follow them
without being asked again. This file is the single source: Claude Code reads it through
`CLAUDE.md`; Codex, Cursor, Copilot and others read `AGENTS.md` directly. Don't copy these
rules into other files; point to this one.

Background: [README.md](README.md) (what the tool does, usage, data sources, how to add
an agent), [CHANGELOG.md](CHANGELOG.md) (user-visible changes).

When instructions conflict, the maintainer's instruction in the current task wins, then
this file, then the patterns in existing code.

## Project at a glance

- `agburn` is a CLI that joins cost and token data from ccusage with session titles and
  activity times read from each agent's local files, one row per session.
- Python 3.9+, **standard library only** at runtime (`dependencies = []`). Dev tools are
  `pytest` and `ruff` (`pip install -e '.[dev]'`).
- Rust migration: `src/main.rs`, `tests/*.rs`, root Cargo project and committed Cargo.lock.
  Rust 1.100.1 is the pinned toolchain and MSRV; Python remains the primary CLI.
- Layout: `src/agburn/cli.py` (argument parsing, entry point), `aggregate.py` (folding
  child sessions into parents), `render.py` (pretty/csv/json/jsonl output),
  `pricing.py` (running ccusage), `common.py` (shared types such as `Metadata`,
  timestamp parsing), `providers/<agent>.py` (one reader per agent).
- `ai_usage.sh` is the original single-file script the package was ported from. Don't
  change it; new behaviour goes into the package.

## Task modes and scope

- **Modes:**
  - *Implement or fix:* follow the full workflow below (design, test-first, verify, stop
    for approval).
  - *Review:* read-only unless asked to edit. Check claims against the code and by
    running tests rather than speculating.
  - *Question or explain:* read-only; make no edits.
  - *Docs-only:* edit documentation only; skip tests and lint.
- **Scope control:** touch only what the task requires. Don't reformat untouched files or
  refactor nearby code; note pre-existing issues in your summary instead. Ask before
  adding any runtime dependency, raising the minimum Python version, making agburn
  contact the network itself, reading files outside the documented data sources, or
  changing user-visible behaviour (flags, columns, output formats) the task didn't ask
  for.
- **Ambiguity:** stop and ask when instructions conflict, scope is unclear, or a change
  alters user-visible behaviour that hasn't been agreed. For minor implementation
  choices, pick the plain option and state the assumption in your handoff.

## How to write code

1. **Interface first, then tests, then implementation.** Define the functions, types and
   signatures with docstrings and minimal stub bodies that import and run. Write fully
   functional tests that assert the intended behaviour, and watch those assertions fail
   because the implementation is missing. Never use `raise NotImplementedError`, an
   unconditional failure, or a placeholder assertion to manufacture a failing test. Then
   implement until the tests pass. This is the order of work, not of commits: never
   commit a stub.
2. **Bugs: one commit each.** Each bug gets its own failing test → fix → verify, and its
   own commit. Order fixes so each commit is safe on its own (a fix that surfaces new
   errors lands after the fix that handles them). See "Commits and pushing" for when to
   stop for approval.
3. **Plan before big work.** For multi-part work, write a plan with severity or priority,
   get it reviewed, then implement.
   - Put the user-facing entry point (a flag, an output column) early in the commit
     sequence, as soon as the underlying path can safely run, so the maintainer can
     exercise each increment from the command line. Don't leave a feature unreachable
     until its final step; unit tests don't replace trying it.
   - A multi-part plan is saved as `docs/plans/<topic>.md`: context, decisions,
     behaviour, the commit sequence and how it's verified.
   - A review's fix list is saved as `docs/reviews/<topic>.md`: the findings, their
     severity (P0–P3, defined in "Code review" below), and the commit sequence that
     fixes them.
   - Keep the file true while the work is in progress (status line, changed steps).
     Once the work is done the file is frozen. The one later edit allowed is adding a
     link to a review that fixes something the plan delivered.
4. **Prove it on real data.** A feature isn't done because unit tests pass: run the CLI
   against your real local agent files and check the output makes sense (see
   "Verifying"). That output is private; never paste it into commits, docs or tests.

## Code design

These rules apply to code you write or change. Existing code may not follow them: don't
copy its violations into new code, and don't refactor code outside your task to fix
them. Note what you saw in the summary instead. Where the rules conflict, the earlier
one wins.

The rules govern the project's own code and logic. Where the language or standard library
sets a convention, the convention wins (dunder methods, `argparse` patterns, iterator
protocols, `dict.pop` both changing state and returning a value).

1. **Correct and readable before clever.** Code is read far more than it's written.
   Prefer the plain version unless a measurement says otherwise.
2. **Names say what things mean.** Name variables, types and functions after what they
   are in the problem, not their type or role in the code (`child_sessions`, not
   `list2`; no `Manager`, `Helper`, `Util`, `Data`, `Info`). A name that needs a comment
   to explain it is the wrong name. Booleans read as facts (`is_child`, `has_title`).
3. **One responsibility per unit.** A module or class has one reason to change. If
   describing it takes "and", or its parts don't use each other's state, split it. A
   function does one thing at one level of abstraction: it either decides or does the
   detail, not both. Extract when a block needs a comment to say what it does, not to
   reach a line count.
4. **Dependencies point inward.** Logic (parsing, aggregation, rendering) doesn't reach
   for the environment: pass the home directory, time window, clock and ccusage results
   in as parameters rather than calling `Path.home()`, `datetime.now()` or `subprocess`
   from inside it. Keep those calls at the edge (`cli.py`, `pricing.py`) so logic is
   testable without the user's files, the clock or the network.
5. **No speculative abstraction.** Add a base class, protocol, registry or extension
   point only when there's a second implementation or a test double that needs it now.
   Duplicate twice before extracting a shared helper (rule of three), and only merge
   code that changes for the same reason. This is about sharing code between call
   sites; extracting a block inside one unit to name it (rule 3) needs no second use.
6. **No hidden effects.** A function either answers a question or changes state, not
   both, and its name says which. Don't mutate arguments or shared state that the
   signature doesn't make obvious. Prefer values and immutability (tuples, frozen
   dataclasses); keep mutable state in one owner.
7. **Errors are explicit.** Handle or propagate every error; never swallow one silently
   or turn it into a default value without saying why. No bare `except:` or broad
   `except Exception: pass`. Validate at the boundary (CLI arguments, files on disk,
   ccusage output), then trust the data inside. Agent files are untrusted input:
   malformed lines are skipped deliberately and the code says so. Don't use `assert`
   for conditions that can happen at runtime. Errors the user can act on reach them as
   a clear message and a non-zero exit code, not a traceback.
8. **Small, honest interfaces.** Keep things as private as possible (leading
   underscore for module-internal names). Few parameters (group related ones into a
   dataclass past about three; keyword-only for options); no Boolean flag that switches
   a function between two behaviours: write two functions.
9. **Tests are code too.** Each test checks one behaviour, has a name that states it, and
   is fast, independent and repeatable. A unit test asserts one specific operation (or a
   closely related chain) and its result. Split scenarios that exercise independent
   operations so a failure identifies the broken behaviour immediately; keep broader
   scenarios in CLI-level tests. Test through public behaviour, not private details
   (see also "Verifying").
10. **Every comment has a reason to exist.** A comment that restates what the code
    already says is noise: it costs reading time and goes stale when the code changes.
    Delete it, or improve the names until it isn't needed.
    - Keep a comment only when it says something the code can't: why it's done this
      way, a constraint or invariant, a trade-off or rejected alternative, a workaround
      and what it works around (for example a reverse-engineered file format), or a
      reference (a plan, an issue, a spec).
    - Public functions whose contract isn't obvious from the signature get a docstring
      stating it: what it promises, what it expects, what it raises.
    - Test: if deleting the comment loses no information a reader couldn't get from the
      code in a few seconds, delete it.
    - No commented-out code, no changelogs or author notes in comments (that's what
      version control is for), no `TODO` without where it's tracked.
11. **Meaningful numbers have names.** Don't scatter magic numbers through source or test
    files. Express meaningful values as module-level constants named for what they
    represent (limits, widths, durations, defaults). Keep constants close to the
    behaviour they govern; share them when they represent the same contract. Ordinary
    counting and indexing literals need no extra names.

Before handing back a change, check its diff against this list and fix what it breaks,
or say why you didn't.

## Runtime constraints

- **Python standard library only.** No third-party runtime imports; dev-only tools stay
  in the `dev` extra while Python remains.
- **Rust dependencies.** The bootstrap uses only the standard library. Add minimal,
  maintained crates only when an implemented path needs them and approval permits them;
  commit Cargo.lock and keep the toolchain/MSRV pinned in sync. Record native build/link
  requirements and license notices for added dependencies.
- **Python 3.9 compatible.** Keep `from __future__ import annotations` in modules that
  use `X | None` hints; no `match`, no 3.10+ standard-library APIs, no
  parenthesised context managers. CI tests on 3.9 and 3.13.
- **macOS and Linux.** Build paths with `pathlib` in Python and `std::path` in Rust;
  don't assume one platform's home layout beyond the documented data sources.
- **Privacy.** agburn reads only the files listed under "Data sources & privacy" in the
  README and never sends anything anywhere itself; ccusage is the only external
  process. Adding a data source means updating that table in the same change.
- **Undocumented formats.** Agent files (especially Antigravity) can change without
  notice. Readers tolerate missing fields and malformed lines, and a format change in
  one agent never breaks the others' rows.
- **Performance.** Measure before optimizing (code-design rule 1) and record
  before/after numbers in the plan or commit message. Skip files untouched since the
  time window and read only the selected agent's files.

## Code review

Judge changes against "Code design", "Runtime constraints", and test coverage.

- **Severity scale** (also used in `docs/reviews/<topic>.md` and fix plans):
  - **P0 (Critical):** wrong costs or totals, data leaving the machine, crash on
    ordinary input, or writing to the user's agent files. Blocks commit/merge.
  - **P1 (High):** broken behaviour, an agent's rows silently missing, unhandled error
    on a real path, or a Python 3.9 / platform incompatibility. Blocks commit/merge.
  - **P2 (Medium):** edge-case bug, missing test for non-trivial logic, or clear
    design-rule violation in new code. Fix before closing the work.
  - **P3 (Low):** clarity, naming, minor cleanup, or non-blocking polish.
- **Findings format:** cite `file:line`, severity, what fails (or which rule is broken),
  and a concrete fix. Verify suspected issues in the code or with a test instead of
  guessing. Separate pre-existing issues from issues introduced by the diff.

## Verifying

Before implementing, run the smallest relevant check that demonstrates the intended
failure, usually a filtered test (`pytest -q tests/test_cli.py -k <name>`). Don't run
the full suite just to establish the failing baseline.

The full check, which CI also runs, is:

```bash
ruff check .
```

```bash
pytest -q
```

While Python remains, run both before every commit; together they take seconds.
Rust changes also require `cargo fmt --check`,
`cargo clippy --offline --locked --all-targets -- -D warnings` and
`cargo test --offline --locked`. Use process-level Rust integration tests for CLI behavior;
keep their inputs synthetic and independent of real home directories and the network.
Rust CI runs on Ubuntu and macOS with the pinned toolchain. Then run the CLI on real
data for any change to collection, aggregation or output:

```bash
python -m agburn -n 5
```

```bash
python -m agburn -n 5 -f json
```

Check the affected agents, flags and formats; that output is private (see "How to
write code" rule 4).

- **Never describe selective results as full verification.** Reuse successful results
  when the reviewed change is unchanged: approval to commit does not itself require
  another run. Rerun only when code, tests, dependencies or relevant environment
  conditions have changed since. A change that touches only documentation needs no
  tests and does not invalidate earlier results.
- CI runs on **Ubuntu and macOS** with **Python 3.9 and 3.13** and must pass on all
  four. If a 3.9 interpreter is available locally (for example
  `uv run --python 3.9 --with pytest pytest -q`), use it when touching syntax or
  standard-library APIs; otherwise say it wasn't checked and rely on CI.
- CI's `ruff` version is right if it disagrees with your local one.
- **Tests never touch the real home directory or network.** Build inputs with the
  `fake_home` fixture in `tests/conftest.py`, patch `Path.home` and `pricing.sessions`
  as `tests/test_cli.py` does, and keep fixture data synthetic. Tests leave nothing
  behind outside `tmp_path`.
- Don't keep tests that can't fail (constants checked against themselves, mocks
  asserting their own return values).
- **No flaky timing tests:** no wall-clock sleeps or fixed wall-time thresholds. Inject
  the clock or set file times explicitly (`freeze_mtime`).
- **Honest reporting:** never claim a check passed unless you ran it after your final
  edit and saw it pass. If a check could not run or was skipped (no Bun for ccusage,
  sandbox limits, docs-only change), state which check was skipped and why.

### Verifying in a sandboxed worker

A sandboxed or headless worker may be unable to run ccusage (Bun fetching from npm) or
read the real agent folders. It runs `ruff check .` and `pytest -q`, which need neither,
and reports the real-data run as skipped. Every command gets a timeout from the worker's
tool; when one fires, stop the process and report the tail of its log rather than
rerunning it unchanged. A failure caused only by a denied service is reported, not
changed to pass in the worker.

## Commits and pushing

- **Commit only when the maintainer says "commit"; push only when they say "push"**
  ("commit and push" means both). "Push when the check passes" means wait for CI green.
- **By default, stop after each logical change.** Implement and verify one commit's
  worth of work, then wait for approval before committing or starting the next. Never
  pile several fixes or steps into one dirty working tree. New code is reviewed before
  it's committed, so this is always the rule for implementation work.
- **Batches only when told.** The maintainer may say to commit and carry on, usually for
  a list of bug fixes. Then commit each fix on its own once it's verified and move to
  the next without pausing. Stop and ask if a fix turns out bigger or different than
  planned.
- Each commit is **one logical change** and passes `ruff check .` and `pytest -q`. Aim
  for **at most 250 changed lines**, counting tests and docs; going over is fine only to
  keep one logical change together, and **350 is the hard limit**. Split larger work
  into a sequence of commits.
- Never commit failing, skipped or disabled tests.
- **Commit messages:** short imperative subject, optionally `<Area>: <subject>` (for
  example `CLI:`, `Providers:`, `Render:`, `Tests:`, `Docs:`, `CI:`), plain text
  without emoji, then a body saying what changed and why.
- **Git safety:** work on `main` unless asked to use a branch. Never force-push, rewrite
  or amend pushed history, or run destructive commands (`git reset --hard`,
  `git checkout -- .`, `git clean -fd`) without explicit approval. Stage only the files
  belonging to your change (`git add <paths>`); never use `git add -A` or
  `git commit -a`, so unrelated or parallel work in the tree is left untouched.
- **Handoff summary:** when handing back a change or stopping for approval, briefly
  report: (1) what changed and why, (2) verification results (exact checks run or
  skipped and why), (3) assumptions made or deviations from these rules, and
  (4) pre-existing issues noticed outside scope.

## Documentation

- **When to create docs:** a multi-part plan in `docs/plans/` and a review's fix list in
  `docs/reviews/`, as described in "Plan before big work". Don't create other side
  documents.
- **When to update docs**, in the same change as the code:
  - [README.md](README.md): flags and usage examples, the column table, configuration
    variables, the data-sources table, and the "Adding an agent" steps.
  - [CHANGELOG.md](CHANGELOG.md): one line per user-visible change or fix under the
    unreleased version. Internal refactors and test-only changes don't go here.
  - `--help` text in `cli.py` stays consistent with the README.
- **Public repository hygiene:** never include real session titles, prompts, paths,
  user names or costs from your own machine in code, tests, docs or commits; use
  synthetic examples.
- **Style:** keep prose concise and plain (no emoji), and wrap Markdown lines at
  ~90–95 characters.
