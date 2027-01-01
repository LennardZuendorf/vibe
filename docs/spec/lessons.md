# Lessons

Rules from mistakes, one entry each: what went wrong, the rule, tags, date.
Read by tag, not whole: `vibe-spec lessons-for <tag>...`; without a tag it lists the tags.
A tag names an area, or a flow state whose orders print the entry.
Add entries at wrap-up. Merge or delete an entry when its subject is gone.
The longer text before the 2026-12-22 pruning: `git show 2d9efab:docs/spec/lessons.md`.
Lessons here apply everywhere. The others are in `lessons/<topic>.md`; `vibe memory for <path>...` finds them.

### A guard is only as strong as the capability it bans, not the spelling it matches
**Pattern:** One scan failed review three times: each fix banned the reported spelling and left the next one open.
**Rule:** Do not patch a guard per evasion. State the invariant as "no module may obtain X by any means unless allowlisted" and enforce a mechanical property that holds for any syntax. Match the whole comment-stripped file, pin exemptions by exact line and count, and list the evasions you tried on your fix.
**Pinned-by:** final whole-branch review, spec v0.4 phase 1 (2026-10-13)
**Tags:** guards, review
**Date:** 2026-08-13

### Porting a script destroys the oracle that proves the port — freeze it first
**Pattern:** Two blocking hooks were ported in place; restoring the originals later exposed 30 divergences and a session-wedging loop.
**Rule:** Before you replace an implementation, save its predecessor's behaviour as fixtures or a frozen copy and compare against it. Start with anything that can block, delete or halt. Where the old code disagrees with itself, follow the fail-safe branch and pin the difference.
**Pinned-by:** final whole-branch review, spec v0.4 phase 1 (2026-10-13)
**Tags:** refactor, hooks
**Date:** 2026-08-13

### A comment that claims safety needs a test
**Pattern:** "Tests never ship" was false: 8,313 lines of tests landed in every install, and another guard's exemption relied on that comment.
**Rule:** Test a comment's safety or scope claim, or delete the comment. When a fix proves a comment wrong, correct it in the same commit.
**Tags:** docs, install, review
**Date:** 2026-08-13

### Re-run every check after the last edit
**Pattern:** A gate ran before the final edit, the report claimed a pass, and the gate then failed.
**Rule:** Run each gate after the last edit and paste that output. Run the CI entry (`bash tests/run.sh`), not only cargo: embedded copies, shellcheck and adapter suites fail on their own.
**Tags:** verification, ci, process, feature.verify, quick.verify
**Date:** 2026-11-30

### Check that a scripted edit landed and hit nothing else
**Pattern:** One replace silently matched nothing, one overwrote a row in the wrong table, one reported revert was a no-op, and `patch` committed `.orig` files.
**Rule:** After a scripted edit, grep for the new text and read the whole diff. Anchor a table row by its table. Prove a revert with an empty `git diff <base> -- <path>`; `git checkout <path>` restores the index, not the base.
**Tags:** process, verification, git
**Date:** 2026-11-30

### Sweep for the meaning, not one spelling
**Pattern:** Retired defaults and renamed commands survived in split argv, helper scripts, tests and prose after a one-pattern grep.
**Rule:** List every form first: path, file name, step reference, single-line and multi-line argv, short command name, prose. Fix the callers in the same change, pin the invariant with a test, and run the workspace tests with `--no-fail-fast`.
**Tags:** cli, docs, refactor, review
**Date:** 2026-11-30

### A failed step must stop the steps that depend on it
**Pattern:** A staging check failed and the shell still committed; a spec write ran although the state change before it had failed.
**Rule:** Run a check and the mutation it protects as separate commands, and read the first result. Under `set -e`, a non-final `test A && test B` never aborts: write `test ... || fail`.
**Tags:** bash, process, git
**Date:** 2026-11-29

### Fetch and compare with main before you plan and before you push
**Pattern:** Work was built on a stale base, a verified merge was already behind, and two branches took the same decision number.
**Rule:** Run `git fetch` and `git rev-list --left-right --count HEAD...origin/main` before you plan, before a push and after it. Check `docs/spec/decisions/` on the base before you number a decision. When both sides built one thing, keep one.
**Tags:** git, planning, process, feature.design
**Date:** 2026-11-30

### A clean merge does not prove the behaviour
**Pattern:** After ports and merges, new delete sites were unguarded, exemptions were missing and generated blocks conflicted.
**Rule:** Port the tests first and see them fail on the new base. Search the merged tree for every site the change must cover. Regenerate generated files, then run the CI entry on the result.
**Tags:** git, refactor, review
**Date:** 2026-11-04

### Give each worker its own worktree and base commit
**Pattern:** A workflow's `isolation: 'worktree'` branches from the default branch, not from yours, and does not warn.
**Rule:** Give the worker a SHA. It runs `git worktree add -b <branch> <path> <sha>` and checks `git rev-parse HEAD` before its first edit.
**Tags:** git, process, orchestration
**Date:** 2026-10-24

### Probe in a repository of its own
**Pattern:** Probes in a subfolder walked up, imported into the real spec and installed a hook in the real git directory.
**Rule:** Create a probe folder outside the checkout and run `git init` and, for spec commands, `vibe-spec init` there first.
**Tags:** process, spec, git
**Date:** 2026-10-19

### List paths before you read them
**Pattern:** Reads of remembered or guessed paths failed after branch changes and hid which revision was in use.
**Rule:** After a checkout changes, confirm the branch and run `rg --files`. Quote globs. Check a command's `--help`, not its sibling's syntax. A sandbox network error is not a credential or product failure: retry with permitted access.
**Tags:** process, git, cli
**Date:** 2026-11-12

### Never disable commit signing
**Pattern:** Commits failed while the SSH signing agent was locked.
**Rule:** Run `ssh-add -l` before a batch of commits. If it fails, leave the work staged and report it.
**Tags:** git, process
**Date:** 2026-10-17

### A must-fix finding is fixed in its own task
**Pattern:** A finding marked must-fix was parked and came back as the branch's only Critical.
**Rule:** Fix what a rule requires in the task's own review loop. Defer only polish.
**Tags:** review, process
**Date:** 2026-10-13

### Name the state in which a guarantee is false, then test it
**Pattern:** "This copy is exactly that commit" held for edits and untracked files, and was false in a sparse checkout.
**Rule:** For a claim that others will trust, list the ways Git or the host can make it untrue (sparse, submodules, filters, replace refs, HEAD moving) and test or document each.
**Tags:** git, review, guards
**Date:** 2026-12-25

### Run the lint job's own commands before a push
**Rule:** Run the lint job's own commands before a push A passing test suite and clippy do not cover formatting. Before a push, run `cargo fmt --all --check` or the repository's lint script, also when a builder reports green.
**Date:** 2027-01-01
