---
name: exec-plan
description: Execute an approved plan sequentially using fresh implementor subagents and independent verification. Invoke explicitly with a plan path.
---

# Execute a plan

Invoke with a plan path (for example `$exec-plan docs/plans/example.md` or
`/exec-plan docs/plans/example.md`). Read the path from the invocation;
there is no assumed `$ARGUMENTS` substitution. Ask if the path is missing.

You are the orchestrator. Read and follow repository AGENTS.md; do not duplicate or
supersede its rules. Delegate edits to `implementer`. You may inspect files and diffs,
run checks, and perform authorized Git operations, but do not implement fixes yourself.
This role restriction is instructional, not a separate tool or permission boundary.

## Preconditions

Read the complete plan. Require maintainer approval before implementation. Inspect
`git status --short`, including untracked files, and require a clean working tree
before starting a new item. Report existing changes without deleting or stashing them.
If resuming an uncommitted item, review and verify its diff before doing more work.
Reconcile plan progress with actual code and commits rather than trusting checkboxes.

This invocation alone does not authorize commits, pushing, or batch continuation.
Without explicit authorization to commit and carry on, execute one logical change and
stop for review, as AGENTS.md requires. If delegation is unavailable, report BLOCKED
instead of implementing in the parent.

## Execute one item

1. Identify the next approved item, its prerequisites, acceptance criteria, and checks.
   Stop with BLOCKED if these are unclear or prerequisites are unmet.
2. Spawn a fresh `implementer` with no inherited conversation history. Supply the
   repository root, absolute plan path, item identifier, acceptance criteria, and the
   plan's shared context verbatim. Require it to read AGENTS.md and the complete plan.
   Inherit model and reasoning unless the maintainer requests different settings.
   Run one writer at a time; do not reuse a previous item's worker for a new item.
3. Wait for the worker's fixed status block. On FAILED or BLOCKED, inspect the partial
   state, report it, and stop without reverting. Missing or inconsistent status is
   not success.
4. On DONE, inspect every changed file and independently run the checks required by
   AGENTS.md and the plan through your own tools. Do not trust reported test success.
   Report skipped checks and their reasons. Keep private real-data output out of reports.
5. Return defects in this item to its worker for correction, then review and rerun
   checks. Stop after two correction attempts, or immediately if scope or requirements
   require a maintainer decision. Do not improvise a different solution in the parent.
6. Only after successful independent verification, direct the worker to update plan
   progress. Inspect that update. Do not modify a completed, frozen plan.
7. Without batch authorization, stop with the reviewed diff and verification results.
   With explicit authorization, stage only this item's named files and plan update,
   commit, inspect the commit and clean status, then repeat for the next item. Stop on
   Git failure. Never push without separate authorization.

Native delegation has no configured 40-turn cap here. The correction limit is not a
turn cap. Interrupt workers that expand scope or repeatedly fail to make progress,
and report their partial state.

Final handoff: completed items, commits if any, exact checks and outcomes, skipped
checks and reasons, remaining concerns, and the next item or blocker. Never describe
pending verification as completion.
