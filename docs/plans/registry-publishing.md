# npm, PyPI, and Homebrew publishing

Status: complete. All three items and the npm, PyPI, and Homebrew channels are complete.

## Context

The npm and PyPI organizations are ready. New agburn releases should publish packages
to both indices and update Homebrew. Existing GitHub release binaries should populate
older registry versions and supply the current Homebrew formula.

The current release workflow already calls cli-pack v1.1.0, but registry jobs require
`PUBLISH_NPM=true`, `PUBLISH_PYPI=true`, and `PUBLISH_HOMEBREW=true`.
Manual dispatches only build and smoke-test;
they cannot publish an existing release. Packaging metadata still names
`edudar/agburn`, although GitHub now hosts the repository at `edudar-dev/agburn`.

GitHub has published `v0.1.0` and `v0.2.0`, each with five platform archives and
`SHA256SUMS.txt`. Registry contents and private publisher settings have not been verified.
The existing tap is `edudar-dev/homebrew-agburn`. Its `Formula/agburn.rb` already serves
`0.2.0` but still uses release URLs under the old GitHub owner.

## Decisions and behavior

- P1: Publish npm and PyPI and update Homebrew automatically after the GitHub Release
  succeeds. Remove all three opt-in variable gates once authentication is configured.
- P1: Keep publishing in `release.yml`, so automatic releases and manual backfills use
  the same Trusted Publisher workflow identity.
- P1: Add manual inputs for an existing release tag, channel selection (`all`, `npm`,
  `pypi`, or `homebrew`), and a dry run. An empty tag preserves build-only dispatch.
  An existing tag skips Rust builds and GitHub Release creation and publishes from
  the existing archives after cli-pack verifies their checksums.
- P1: Validate that the requested backfill is an existing, published stable release.
  Reject missing tags, drafts, and prereleases before any upload. Supporting new
  prerelease publishing policies is outside this change.
- P1: Use the current workflow and corrected packaging configuration for backfills,
  rather than checking out old tags containing the old publishing setup. Binary
  payloads come from the selected release; package documentation comes from checkout.
- P1: Correct the packaging repository and affected cli-pack action references to
  `edudar-dev`. Preserve npm `@edudar.dev/agburn` and PyPI `agburn`, subject to confirming
  that these match the prepared organizations. Update Cargo's repository URL too.
- P1: Set the tap to `edudar-dev/homebrew-agburn` and update the documented install
  command to `brew install edudar-dev/agburn/agburn`. Configure `HOMEBREW_TAP_TOKEN`
  with contents-write access to that tap; the source repository's `GITHUB_TOKEN`
  does not grant cross-repository write access. Keep the credential in Actions secrets.
- P1: Use OIDC for routine npm and PyPI uploads. Explicitly install an npm CLI supporting
  Trusted Publishing; Node 22 alone does not guarantee the required npm version.
  Ensure Python is available for both cli-pack publishers, including the npm job.
- P1: Configure trust for all six npm packages: the wrapper and its `darwin-arm64`,
  `darwin-x64`, `linux-arm64`, `linux-x64`, and `win32-x64` platform packages. PyPI needs
  one project publisher for all five wheels. Trust identifies owner `edudar-dev`,
  repository `agburn`, and workflow filename `release.yml`; any environment must match.
- P1: npm trust requires existing packages. If they do not exist, bootstrap the first
  version using the maintainer's authenticated npm session or a temporary publishing
  credential, then configure trust. Never put credentials in source or ask for them
  in chat. PyPI supports a pending publisher for a new project; organization readiness
  alone does not establish either registry's publishing authorization.
- P2: Publish missing versions oldest first (`v0.1.0`, then `v0.2.0`) and verify that npm
  `latest` finishes at `0.2.0`. Backfilling an older version after a newer one exists
  must use an explicit non-default npm dist-tag to avoid moving `latest` backwards.
- P1: Refresh Homebrew's current `0.2.0` formula using corrected release URLs and
  verified checksums. Homebrew has one current unversioned formula, so do not publish
  `0.1.0` over it. Reject older Homebrew backfills before writing to the tap. Historical
  versioned formulae are outside this request. Dry-run older formula rendering only.
- P2: Serialize publishing runs to prevent competing updates to npm tags or the tap.
  Allow selecting one channel when another has already completed.
- P2: Do not promise idempotent retries: cli-pack v1.1.0 fails on already-published npm
  package versions, and its PyPI action does not enable skipping existing files.
  Check registry state before uploading. If a partial upload needs package-level retry
  support, stop and scope that cli-pack change separately instead of hiding failures.
- P2: Keep the runtime, Rust dependencies, agent data sources, and release binaries
  unchanged. Do not retag, rebuild, or replace previously published GitHub assets.

## Commit and execution sequence

1. **P1 — Enable publishing and expose existing-release dispatch.** One
   logical code change: update `release.yml`, packaging repository metadata, affected
   cli-pack references, README publishing instructions, and an Unreleased changelog
   entry. Include workflow validation for automatic publishing, build-only dispatch,
   backfill, channel selection, dry run, and invalid-release/downgrade rejection. Keep the
   change within the repository's 350-line limit. Stop for review before committing.
2. **P1 — Configure and prove publishing authorization.** After the workflow is
   reviewed, committed, and pushed on the maintainer's instruction, confirm the npm
   scope, PyPI project ownership, and package existence. Complete npm bootstrap if
   needed, configure all Trusted Publishers and the tap credential, and dry-run both
   existing releases across all three channels.
   Report any sign-in or 2FA step requiring the maintainer.
3. **P1 — Backfill and verify installation.** Publish each missing version in order,
   inspect all six npm packages and five PyPI wheels per version, then install pinned
   `0.1.0` and `0.2.0` packages in isolated temporary directories. Check `agburn
   --version`, `agburn --help`, and bundled `ccusage --version`. Verify the default
   install resolves to `0.2.0`. Refresh Homebrew at `0.2.0`, inspect the formula's four
   platform URLs/checksums, and run an isolated Homebrew install and `brew test agburn`
   on a supported host. Record outcomes here and freeze the completed plan.

## Approved prerequisites

The maintainer approved both prerequisites. The PyPI fix and both Homebrew increments
are committed and pushed. cli-pack [v1.1.1](https://github.com/edudar-dev/cli-pack/releases/tag/v1.1.1)
releases both Homebrew fixes at `75ca2c4310f8b0a3449afae047cb627b2c619d3e`. The agburn
action pins were updated, independently verified, committed and pushed as `f4f7062`.

- P1: Move the official PyPI uploader to a top-level agburn workflow step, retaining
  OIDC, dry-run, and build-only behavior, and add a regression check.
- P1, A: Enforce known Linux glibc minimums in cli-pack Homebrew formulas. Implemented
  and independently verified, committed and pushed as `725db61`; released in v1.1.1.
- P1, B: Fix cli-pack Homebrew fallback binary compatibility discovery and verify both
  historical formulas. Independently verified, committed and pushed as `75ca2c4`; released
  in v1.1.1. The agburn action pins are updated and independently verified.

## Verification

- Before implementation, demonstrate the missing backfill behavior with the smallest
  relevant workflow check. Exercise executable workflow logic with synthetic release
  responses; no private agent files or registry uploads belong in tests.
- Validate workflow syntax and job dependencies, particularly publishing when the
  build and GitHub Release jobs are intentionally skipped during a backfill.
- Verify cli-pack stages both `agburn` and `ccusage` for every platform and derives
  compatibility requirements from the existing binaries without overstating support.
  Older releases lack `release-meta.json`; the implemented Homebrew fallback now
  verifies archive checksums and inspects all configured binaries. Check actual
  compatibility before publishing the generated formula.
- Run `cargo fmt --check`,
  `cargo clippy --offline --locked --all-targets -- -D warnings`, and
  `cargo test --offline --locked` after the code change.
- Run the packaging smoke test and real-release dry runs where the environment permits.
  A denied service or unavailable dependency is reported as skipped or blocked, never
  as a passing check. No collection, aggregation, or rendering change is planned, so
  real agent-data reporting is not required.
- Check successful publishing job logs, public registry metadata, tap contents, and
  isolated installs before claiming the distribution channels are populated.

## Current constraints

The local `gh` command reaches GitHub with escalated network access. npm and PyPI OIDC
publishing succeeded. The corrected Homebrew token successfully wrote to the tap, and
the published formula and installation were verified on macOS arm64.

References: [npm Trusted Publishing](https://docs.npmjs.com/trusted-publishers/),
[npm trust prerequisites](https://docs.npmjs.com/cli/commands/npm-trust/), and
[PyPI pending publishers](https://docs.pypi.org/trusted-publishers/creating-a-project-through-oidc/).

## Execution log

- Item 1: reviewed, independently verified, committed and pushed as `d029b177`.
- Item 2: setup and dry runs complete. At setup completion, all six npm packages had
  `0.1.0` published with `latest` at `0.1.0`; the wrapper depends on the five platform
  packages at that version. All six
  npm Trusted Publishers were created and independently inspected: GitHub repository
  `edudar-dev/agburn`, workflow `release.yml`, and direct publish permission. The
  maintainer confirmed that the PyPI pending publisher for `agburn`, repository
  `edudar-dev/agburn`, workflow `release.yml`, and no environment is listed; the saved
  entry was not independently inspected. The maintainer created a dedicated tap token;
  the source repository's `HOMEBREW_TAP_TOKEN` Actions secret was independently verified
  present, but its value and permissions cannot be read back. Dry runs do not prove
  authenticated OIDC uploads or tap writes.
- Item 3: complete. The [npm v0.2.0 run](https://github.com/edudar-dev/agburn/actions/runs/47961950080)
  succeeded. All six packages expose both versions and have `latest` at `0.2.0`.
  All twelve published archives passed registry integrity and manifest checks; their
  platform binaries matched checksum-verified GitHub release archives. On macOS arm64,
  isolated npm installs of `0.1.0`, `0.2.0`, and the default passed version, help, and
  bundled ccusage version checks; the orchestrator independently repeated these checks.
  The npm portion is complete; Windows runtime installation was not tested.
- The PyPI uploader fix passed independent verification: `cargo fmt --check`,
  `cargo clippy --offline --locked --all-targets -- -D warnings`,
  `cargo test --offline --locked`, `python3 packaging/test-release.py` (four tests), and
  `git diff --check`. `actionlint` is unavailable. The fix was committed and pushed as
  `1ecd5ad`; [agburn CI](https://github.com/edudar-dev/agburn/actions/runs/47985601266)
  passed. The [PyPI dry run](https://github.com/edudar-dev/agburn/actions/runs/47985801618)
  passed with the upload skipped; subsequent PyPI OIDC publishing succeeded.
  Real agent-data reporting is unnecessary because runtime behavior did not change.
- Homebrew increment A passed independent verification: Ruff lint and formatting checks,
  113 Python tests including permanent generated-formula Ruby behavior tests, and
  `git diff --check`. CI is configured with Ruby 3.3.
  Both historical formulas were independently rendered from verified release checksums
  with explicitly supplied inspected compatibility: macOS 14 and Linux glibc 2.39.
  The change was committed and pushed as `725db61`;
  [cli-pack CI](https://github.com/edudar/cli-pack/actions/runs/47985625780) passed
  for this commit; it does not cover increment B.
- Homebrew increment B passed independent verification: `ruff check --no-cache .`,
  `ruff format --check --no-cache .`, `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest
  discover -s tests -q` (116 tests), and `git diff --check`. Independent dry runs for
  both historical releases used a local `gh` stub backed by the existing verified release
  assets. Each generated Sonoma, two glibc 2.39 guards, and four correct URLs and
  checksums. Real Homebrew publication and installation were not run. The change was
  committed and pushed as `75ca2c4`; its CI later passed and cli-pack v1.1.1 was
  released.
- cli-pack [CI](https://github.com/edudar-dev/cli-pack/actions/runs/48010831833) and
  [CodeQL](https://github.com/edudar-dev/cli-pack/actions/runs/48010831606) passed for
  `75ca2c4310f8b0a3449afae047cb627b2c619d3e`, released as v1.1.1. The agburn action pins
  were updated to v1.1.1; the orchestrator independently verified all six pins,
  `cargo fmt --check`, `cargo clippy --offline --locked --all-targets -- -D warnings`,
  `cargo test --offline --locked`, `python3 packaging/test-release.py` (four tests), and
  `git diff --check`. The pin update was committed and pushed as
  `f4f7062b7242ce1a731595322b1c79e4402db887`; [CI](https://github.com/edudar-dev/agburn/actions/runs/48011891502)
  and [CodeQL](https://github.com/edudar-dev/agburn/actions/runs/48011891366) passed.
- The [Homebrew v0.2.0 dry run](https://github.com/edudar-dev/agburn/actions/runs/48011891057)
  passed. The orchestrator independently checked its formula: Sonoma, two glibc 2.39
  guards, and four URLs and checksums matching the existing archive sums. The subsequent
  [live run](https://github.com/edudar-dev/agburn/actions/runs/48012169956) failed on
  git push with HTTP 403 permission denied for `edudar` to `edudar-dev/homebrew-agburn`;
  the tap remained at `d602d19fe259a04928cf149a95c5c9bdf65e4a5c` at that point.
  The maintainer corrected the token repository selection; the second attempt succeeded,
  proving tap write access. The tap advanced to `d5d448c8de96133a850afcef4d0733fb25831969`.
- In an isolated Homebrew prefix, the orchestrator staged the exact dry-run formula over
  a cloned tap. Installation and `brew test edudar-dev/agburn/agburn` passed; `agburn
  --version` reported 0.2.0 and bundled `ccusage --version` reported 20.1.2. An initial
  attempt failed Homebrew’s writable installation check; making the copied Homebrew
  executable read-only allowed the retry to pass. Both installed binaries matched the
  original macOS arm64 release archive. This verifies the generated formula, not the
  published tap. After the successful tap write, a fresh public tap clone confirmed the
  published formula was byte-identical to the dry-run formula, with version 0.2.0, four
  correct URLs and checksums, Sonoma, and two glibc 2.39 guards. An isolated macOS arm64
  reinstall and `brew test edudar-dev/agburn/agburn` passed using that published formula;
  the binaries reported agburn 0.2.0 and ccusage 20.1.2. Source and runtime are unchanged.
- The [PyPI v0.1.0](https://github.com/edudar-dev/agburn/actions/runs/47986499854) and
  [v0.2.0](https://github.com/edudar-dev/agburn/actions/runs/47986699140) publishing
  runs succeeded. All ten public wheels passed SHA-256 checks and their two binaries
  matched the checksum-verified original release archives. Isolated macOS arm64 installs
  of both pinned versions and the default passed version, help, and bundled ccusage
  version checks; the default resolved to `0.2.0`. The orchestrator independently
  repeated the wheel and install checks.
- The earlier [PyPI v0.1.0 run](https://github.com/edudar-dev/agburn/actions/runs/47961795425)
  failed before authentication or upload because the nested action selected the wrong
  container image; the fix in `1ecd5ad` resolved this.

Both all-channel existing-release dry runs succeeded: [v0.1.0](https://github.com/edudar-dev/agburn/actions/runs/47956105090)
and [v0.2.0](https://github.com/edudar-dev/agburn/actions/runs/47956130950). Each ran
all three publishing jobs without uploading and skipped build and GitHub Release jobs.
All five archives for each release passed their published SHA-256 checksums and contain
both binaries. Binary inspection found macOS 14 and glibc 2.39 minimums; the formula
generated by cli-pack v1.1.0 omitted those constraints; v1.1.1 resolved this before the
tap write.

Item 1 checks passed: `cargo fmt --check`,
`cargo clippy --offline --locked --all-targets -- -D warnings`,
`cargo test --offline --locked`, `cargo build --offline --locked`,
`python3 packaging/test-release.py`, and
`git diff --check`. YAML parsing and synthetic executable checks covered automatic
publishing, build-only dispatch, backfills, channel selection, dry runs, invalid releases,
downgrades, cancellation, and registry/API failures. cli-pack v1.1.0 configuration and
local npm/PyPI/install.sh packaging smoke checks passed with a synthetic ccusage sidecar.
The checks were independently repeated by the orchestrator.

`actionlint` was unavailable. Homebrew publication and installation checks passed as recorded above.
Before the item 1 progress update, the implementation changed 314 lines and the plan
contained 149 lines, totaling 463.
After being informed of the size, the maintainer approved the item 1 exception by
authorizing commit and push. This completed plan is frozen.
