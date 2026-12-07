# npm, PyPI, and Homebrew publishing

Status: item 1 reviewed and independently verified; commit and push authorized.
Items 2 and 3 remain pending.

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

## Verification

- Before implementation, demonstrate the missing backfill behavior with the smallest
  relevant workflow check. Exercise executable workflow logic with synthetic release
  responses; no private agent files or registry uploads belong in tests.
- Validate workflow syntax and job dependencies, particularly publishing when the
  build and GitHub Release jobs are intentionally skipped during a backfill.
- Verify cli-pack stages both `agburn` and `ccusage` for every platform and derives
  compatibility requirements from the existing binaries without overstating support.
  Older releases lack `release-meta.json`; cli-pack's Homebrew fallback does not inspect
  binaries. Check actual compatibility before publishing the generated formula.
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

The local `gh` command cannot reach `api.github.com` in this sandbox. The connected
GitHub tool can read release metadata, but does not expose repository variable or
publisher configuration management. External setup and dispatch availability must be
confirmed before execution. No workflow or registry state has been changed yet.

References: [npm Trusted Publishing](https://docs.npmjs.com/trusted-publishers/),
[npm trust prerequisites](https://docs.npmjs.com/cli/commands/npm-trust/), and
[PyPI pending publishers](https://docs.pypi.org/trusted-publishers/creating-a-project-through-oidc/).

## Execution log

- Item 1: reviewed and independently verified; commit and push authorized, not yet performed.
- Item 2: pending item 1 commit and push and external publishing authentication setup.
- Item 3: pending item 2, registry-state inspection, and publishing authorization.

Item 1 checks passed: `cargo fmt --check`,
`cargo clippy --offline --locked --all-targets -- -D warnings`,
`cargo test --offline --locked`, `cargo build --offline --locked`,
`python3 packaging/test-release.py`, and
`git diff --check`. YAML parsing and synthetic executable checks covered automatic
publishing, build-only dispatch, backfills, channel selection, dry runs, invalid releases,
downgrades, cancellation, and registry/API failures. cli-pack v1.1.0 configuration and
local npm/PyPI/install.sh packaging smoke checks passed with a synthetic ccusage sidecar.
The checks were independently repeated by the orchestrator.

`actionlint` was unavailable. Real-release dry runs, older-binary compatibility checks,
registry publication, and registry/Homebrew installation checks were not run: GitHub API
network access is blocked locally, and publishing credentials/trust remain unconfirmed.
No commits, pushes, remote writes, or publication occurred. Before this progress update,
the implementation changed 314 lines and the plan contained 149 lines, totaling 463.
After being informed of the size, the maintainer approved the item 1 exception by
authorizing commit and push. This plan remains open for items 2 and 3.
