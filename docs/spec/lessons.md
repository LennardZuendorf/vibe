# Lessons

Rules from mistakes, one entry each: what went wrong, the rule, tags, date.
Read by tag, not whole: `vibe-spec lessons-for <tag>...`; without a tag it lists the tags.
A tag names an area, or a flow state whose orders print the entry.
Add entries at wrap-up. Merge or delete an entry when its subject is gone.
The longer text before the 2026-12-22 pruning: `git show 2d9efab:docs/spec/lessons.md`.

### A guard is only as strong as the capability it bans, not the spelling it matches
**Pattern:** One scan failed review three times: each fix banned the reported spelling and left the next one open.
**Rule:** When a guard is evaded, do not add a pattern for the evasion. State the invariant as "no module may obtain X by any means unless allowlisted" and enforce a mechanical property that holds for any syntax. Match the whole comment-stripped file, pin exemptions by exact line and count, and list the evasions you tried against your own fix.
**Pinned-by:** final whole-branch review, spec v0.4 phase 1 (2026-10-13)
**Tags:** guards, review
**Date:** 2026-08-13

### Porting a script destroys the oracle that proves the port — freeze it first
**Pattern:** Two blocking hooks were ported in place; restoring the originals later exposed 30 divergences and a session-wedging loop.
**Rule:** Before you replace an implementation, save its predecessor's behaviour as fixtures or a frozen copy and compare against it. Start with anything that can block, delete or halt. Where the old code disagrees with itself, follow the fail-safe branch and pin the difference.
**Pinned-by:** final whole-branch review, spec v0.4 phase 1 (2026-10-13)
**Tags:** refactor, hooks
**Date:** 2026-08-13

### A check that examines nothing must fail loudly
**Pattern:** A lint scanned zero files, parity tests asserted nothing without `jq`, and an empty imported file read as a broken import; each looked like a real result.
**Rule:** Make every check assert a floor on what it examined. After you plant a mutant, confirm it landed (`git diff --numstat`). To test a loader, put a canary line in the content.
**Tags:** guards, tests, verification, feature.verify
**Date:** 2026-12-04

### See each test fail for its own reason
**Pattern:** Tests written after the code, or shown red by stubbing the whole command, left untested paths; one red run mixed fixture errors with the real defect.
**Rule:** Write the failing test first. Break one behaviour at a time and watch its own test fail. When you correct a fixture, run it against the original source again. A passing plan or compile does not prove that a guard discriminates.
**Tags:** tests, planning, feature.impl, quick.fix
**Date:** 2026-11-29

### Assert the expected value, not only that two sides agree
**Pattern:** Parity tests stayed green while both writers carried the same bug, one compared side did not exist, and skipped cells hid a block-to-allow regression.
**Rule:** Run the producer first and confirm it emits what you compare. Assert the absolute value on each side. Pin an intended difference per case and keep every other case compared; never assert text the old output already had.
**Tags:** tests, refactor
**Date:** 2026-11-29

### Test documentation against the code it describes
**Pattern:** Two prose copies agreed with each other and both were wrong about the policy; a hand-typed word list missed half the state names.
**Rule:** When prose restates an enforced rule, compare it with the enforcer, rule by rule. When a guard bans a set of names, read the set from the file that defines it and assert a floor on its size.
**Tags:** docs, guards, flow
**Date:** 2026-10-14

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

### Keep early-exit readers out of `pipefail` pipelines
**Pattern:** `grep -q` closed the pipe early, the producer got SIGPIPE, and CI reported a false failure.
**Rule:** Feed early-exit consumers by redirection or process substitution. Give any command that may read stdin inside a `while read` loop `</dev/null`; a headless CLI eats the loop's input.
**Tags:** bash, ci
**Date:** 2026-11-20

### Shell scripts must hold on stock macOS bash and the CI shellcheck
**Pattern:** Empty arrays broke bash 3.2, a newer local shellcheck missed a CI finding, and zsh read `$branch:` as a modifier.
**Rule:** Expand arrays as `${arr[@]+"${arr[@]}"}`, never write `A && B || C`, and brace a variable before a colon and quote the refspec (`"${branch}:..."`). Trust the CI shellcheck over the local one.
**Tags:** bash, ci, git
**Date:** 2026-12-02

### Compare a red timing test with a clean base before you explain it
**Pattern:** A budget failure was blamed on load and then on the branch; a clean `main` failed the same way, and once the cause was a live cursor in the worktree.
**Rule:** Run the suite alone, then on a clean export of the base on the same machine, and profile the subprocesses. Have no live cursor when a suite times `doctor`.
**Tags:** tests, performance, verification
**Date:** 2026-11-29

### Prove no regression by comparing failures, not counts
**Pattern:** Delegates reported "only baseline failures" from equal counts, and a baseline build that shared the target directory broke the next candidate run.
**Rule:** Diff the sorted FAIL lines against the base commit in a separate worktree with its own `CARGO_TARGET_DIR`. A limit must count the thing it names.
**Tags:** verification, tests, cargo
**Date:** 2026-12-02

### Touch a restored file after a mutation run
**Pattern:** A restore kept the old mtime, so Cargo kept the mutated binary and the real code seemed to fail.
**Rule:** After you restore a mutant, `touch` the file and see the real tree pass on a rebuild before you trust a verdict.
**Tags:** tests, cargo, verification
**Date:** 2026-12-04

### Pin every ambient input a test reads
**Pattern:** Tests read the caller's PATH, cursor, project root, git signing config, `GIT_*` hook variables and host credentials, and passed or failed by machine.
**Rule:** Use the shared test spawn helper. It clears the environment, sets HOME, config, store and PATH to the fixture, turns off `commit.gpgsign`, and deletes a variable that must be unset. Name hosts explicitly unless the test is about detection.
**Tags:** tests, install, hooks, git, hosts
**Date:** 2026-11-29

### Give each test an owned scratch directory
**Pattern:** Shared names raced, an age-based sweep deleted live data, and killed runs leaked 5.8 GiB.
**Rule:** Use `vibe_core::testscratch`; never build a path from `temp_dir()` yourself. Return the `Scratch` owner with every derived path and keep it alive until the last use. Age, name or PID alone never proves that a directory is yours to delete.
**Tags:** tests, rust, safety
**Date:** 2026-12-01

### Build fixtures in the shape production writes
**Pattern:** One-part trees, an optional second plan, seeded files and invented hook tool names hid defects that every real repository would hit.
**Rule:** Create fixtures through the real writer or seeding step. Test the default setup alone before you add optional layers. Take payload names from the host's own output, compute dates from today, and assert absence on path components, not substrings.
**Tags:** tests, spec, hooks, hosts
**Date:** 2026-11-30

### Test each path of a multi-path change alone
**Pattern:** With both roots, all hook tiers or a data directory present, the old path answered and hid that the new one was broken.
**Rule:** Give each new arm a test where only that arm exists, and assert which one answered. When a location or format changes, list every reader, writer, recovery step and subprocess, and move them together.
**Tags:** refactor, tests, hooks, flow
**Date:** 2026-11-30

### Find out which binary a test runs
**Pattern:** Suites that hardcode `target/debug` reported a missing binary or tested an old one when Cargo built elsewhere.
**Rule:** Check the lookup path before you move build output, and link the isolated build to it. Run a plugin test through its wrapper, which sets the fixture variables. Record the `cargo` and `rustc` versions that the command really used.
**Tags:** tests, cargo, verification
**Date:** 2026-11-21

### Test the exact tree you will ship
**Pattern:** A clean-clone test installed the previous commit, and a fixture that copied ignored caches stalled.
**Rule:** Commit or snapshot the candidate, then verify the cloned SHA. Copy only tracked and non-ignored files. Check links and prerequisites in each installed layout, not only in the source.
**Tags:** release, install, verification
**Date:** 2026-11-12

### Test an installable tool in a bare directory
**Pattern:** `orders` worked in every in-repo test and returned `unknown` in a fresh install, because only this repository had the marker it searched for.
**Rule:** Test from a fresh `mktemp -d` without `.git` or a spec root. Find files by a marker search or relative to the executable, never by counting parent directories. Shipped text says "the spec root", not a fixed path.
**Tags:** install, paths, docs
**Date:** 2026-10-19

### Install and uninstall touch only what vibe owns
**Pattern:** A re-install reset a live cursor, an uninstall could remove user files from shared folders, and a selective re-install lost ownership records.
**Rule:** Keep user and runtime state through a re-install. Delete only recorded paths, never a shared folder. Refresh ownership records only for what this run really deployed. Test with a user file in each shared folder; that test must fail if the code becomes `rm -rf`.
**Tags:** install, safety
**Date:** 2026-10-02

### Match managed markers as whole, ordered lines
**Pattern:** Reversed markers dropped the rest of a user's file, and a substring match claimed a foreign file.
**Rule:** Before you rewrite a managed block, require both markers as exact lines with start before end; otherwise change nothing and say so.
**Tags:** install, safety, docs
**Date:** 2026-10-19

### Probe the real host before you code against it
**Pattern:** Plans assumed flags, config shapes and cache names that the real CLIs reject, and fake hosts passed 400 tests while six live runs each found a defect.
**Rule:** Run the host's own help and listing in a disposable HOME, then write the adapter and its fake. Dogfood a tool that drives agents on a real change with large input. Turn each live defect into a fake-host test.
**Tags:** hosts, install, review
**Date:** 2026-12-04

### A failing cloud setup script stops the session
**Pattern:** A release download got a 403 through the proxy and the session never started; a session with several repositories starts in their parent folder.
**Rule:** Try the release, fall back to a git build, and exit 0 with a note. Test the parent folder and a single repository separately.
**Tags:** cloud, install
**Date:** 2026-12-04

### A hook must tell a block from a crash
**Pattern:** A stale binary's usage error exits 2 like a block, so it stopped every edit; a lost stderr turned a real block into an allow.
**Rule:** Treat an exit as a block only when the whole output matches the block format; map everything else to allow. Capture stderr without a temp file. Test with fake binaries that crash, print usage and block.
**Tags:** hooks, safety
**Date:** 2026-11-02

### A read error is a failure, not an empty value
**Pattern:** Skipped directories and `unwrap_or_default` passed a gate, dropped requirements and truncated a file.
**Rule:** Abort when a read or walk that feeds a gate or a write fails. Test with `chmod 000` and with a symlink.
**Tags:** rust, safety, spec
**Date:** 2026-10-17

### Plan and check everything before the first write
**Pattern:** Commands left half-done state when a later check refused or a second write failed.
**Rule:** Run every refusal check for every step first. Build all writes in memory; let `--dry-run` use the same plan. Write to a temporary name in the target folder, keep the file mode, rename, and restore the originals on failure.
**Tags:** rust, safety, spec, tasks
**Date:** 2026-11-29

### Check the physical path before a write or delete
**Pattern:** Symlinked parents let reads, writes and deletes leave the project, and two spellings of one file overwrote each other.
**Rule:** Resolve the real path of the root and of the target (or its nearest existing parent), then compare by component. Refuse an outside or dangling link. Compare file identity before you merge two writes, and refuse a name that differs only in case.
**Tags:** paths, safety, security, install, spec
**Date:** 2026-11-30

### Normalise both sides of a path comparison
**Pattern:** `docs/../docs/spec`, a root outside the project, `#anchor` and cwd-relative hook paths each gave a wrong or empty answer.
**Rule:** Use the shared path helper for comparison and display. Require `is_file()` where a link must name a file. Test with `..`, a subdirectory and a root outside the project.
**Tags:** paths, rust, spec, hooks
**Date:** 2026-10-19

### Parse git output for the cases it hides
**Pattern:** Quoted names, renames, nested projects, shallow clones and ignored files each gave a gate a wrong answer.
**Rule:** Use `git status --porcelain -z -- .`, strip `--show-prefix`, and consume the origin field of a rename. Use `git log -z`, pass no pathspec for the whole repository, and check `--is-shallow-repository`. List ignored files separately before you warn about data loss.
**Tags:** git, hooks, safety, tasks
**Date:** 2026-11-29

### Test a rewriting tool for each kind of corruption
**Pattern:** `migrate` changed look-alike tokens, link forms, CRLF, frontmatter and true history, and checked only its own count.
**Rule:** Test look-alikes, link forms, line endings, duplicate keys, frontmatter and skipped folders. Compare validation errors before and after, and revert on an increase. Then read the changed prose.
**Tags:** spec, safety, docs
**Date:** 2026-10-19

### Markdown scanners must skip fenced code
**Pattern:** A plan query counted checkboxes inside examples, so a finished task stayed `in-progress`.
**Rule:** Track backtick and tilde fences in every line scanner, and test it on this repository's real plans.
**Tags:** spec, planning, rust
**Date:** 2026-10-15

### An empty answer must say why
**Pattern:** `plan` returned zero rows with exit 0 for a plan written as the docs teach.
**Rule:** Accept every format the reference teaches. When the answer is empty, name the file and the accepted formats on stderr.
**Tags:** cli, spec, planning
**Date:** 2026-11-23

### One owning check per problem
**Pattern:** Three checks reported the same file, and a loose name match let a write pass that the status never showed.
**Rule:** When a new check covers a file, exclude it from the old one, and test that one bad input gives one finding. Gate a write on the same resolved set that the answer reports.
**Tags:** spec, guards, review
**Date:** 2026-11-30

### Keep JSON types apart
**Pattern:** `jq -r` and string conversion turned `false`, `null` and `5` into feature names.
**Rule:** Check the type before you convert. Test null, false, true, zero and their string forms.
**Tags:** flow, bash, rust
**Date:** 2026-11-04

### Bound every backtracking matcher
**Pattern:** `*a*a*a*a*b` took 4.9 s in a matcher that runs in a hook.
**Rule:** Remember failed positions, and pin a hostile pattern under a time bound.
**Tags:** rust, hooks, performance
**Date:** 2026-10-14

### Never infer that a lock owner is dead
**Pattern:** A slow call outlived a freshness window, a second run stole its lock, and both wrote.
**Rule:** Age or PID does not permit removal: `vibe-core` locks never expire. Check the owner token before commit and release. Let `doctor` name every lock file with its age.
**Tags:** locks, rust, safety, tasks
**Date:** 2026-11-29

### Do not hold a shared lock across slow work
**Pattern:** `task remove` held the registry lock during a git command, and other commands failed after two seconds.
**Rule:** Lock the one resource for the whole operation. Take the shared lock only to read and to apply, and check again under it. Join a cancelled worker before the hook returns, and retire ownership before you release the file.
**Tags:** locks, rust, tasks, hooks
**Date:** 2026-11-29

### Prove concurrency with a state, not a sleep
**Pattern:** Timed tests passed while the lock was held and failed under load.
**Rule:** Probe the lock from inside the slow step, or block a real process in a git hook and send SIGKILL there. Wait for a marker, then assert the leftover state and the recovery. Keep load limits separate from the property you prove.
**Tags:** locks, tests, tasks
**Date:** 2026-11-29

### Signal only child processes you still own
**Pattern:** Cleanup signalled process groups that had already exited.
**Rule:** Track each child until it is reaped, and keep a live parent for descendants. Do not use a stored PID after exit. After an interruption, read the receipts before you re-run or clean up.
**Tags:** process, safety, review
**Date:** 2026-11-12

### Use the shared helpers to write and spawn test executables
**Pattern:** Linux CI failed with `Text file busy` when one thread wrote a binary while another spawned.
**Rule:** Write test executables with `write_exec` and `copy_exec`, and run them through the shared spawn helpers. Link the built binary when only its path matters.
**Tags:** tests, rust, ci
**Date:** 2026-11-02

### Recheck authority after every wait
**Pattern:** A checkout, root or branch changed between discovery and write, and a failed lookup fell back to the wrong store.
**Rule:** Resolve the caller's inputs again under the lock, right before the write. Refuse a changed target. Never turn a failed managed lookup into a fallback.
**Tags:** mcp, locks, safety, spec
**Date:** 2026-11-12

### Recovery restores only its own bytes
**Pattern:** Crash recovery could overwrite an edit made after the crash, and equal revisions falsely proved a commit.
**Rule:** Journal exact before and after hashes and an explicit commit proof. Restore only bytes that the transaction wrote, and report other edits as conflicts. Retire a record only when its own receipt is complete.
**Tags:** mcp, safety, spec
**Date:** 2026-11-12

### Reserve the whole reply before you publish
**Pattern:** Work was published and then its response did not fit; a cancelled request released its slot while it still ran.
**Rule:** Size the full response and its errors before new effects. Check cancellation after waits and just before publication; after publication, finish the bookkeeping. Validate real replies against the schema.
**Tags:** mcp, cli
**Date:** 2026-11-12

### Give every client the whole conflict orchestration
**Pattern:** An MCP client could see a conflict but only a file editor could resolve it.
**Rule:** For each conflict you report, offer read, resolve and finish through the same interface, and test that path without an editor.
**Tags:** mcp, planning
**Date:** 2026-11-11

### Separate credentials need separate placeholders
**Pattern:** Two imported servers with different `API_KEY` values both became `${API_KEY}`.
**Rule:** Reserve a placeholder against the input, the store and earlier allocations. Report and skip a target that cannot use the new name.
**Tags:** config, security
**Date:** 2026-11-02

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

### Read the failed CI job's raw log first
**Pattern:** Summaries, a 502 page and a swallowed checker message hid the real cause.
**Rule:** Fetch the exact job log (`gh api --allow-escape-sequences repos/<o>/<r>/actions/jobs/<id>/logs`). Make each suite print the output of a check that fails unexpectedly. Call an unreproduced cause unresolved.
**Tags:** ci, verification
**Date:** 2026-11-02

### Split a CI job by measured time
**Pattern:** A split by directory would have kept 89% of the time in one leg.
**Rule:** Read the step times from the job log before you cut. A shard must reject an unknown suite name and say that it is a subset.
**Tags:** ci, performance
**Date:** 2026-12-06

### Let the receiver publish across repositories
**Pattern:** Direct pushes to the Homebrew tap failed its rules; merges by `GITHUB_TOKEN` start no workflow, and a concurrency group drops waiting runs.
**Rule:** Senders only notify, and fail when that fails. The receiver rebuilds from the latest releases and handles untrusted input without a token.
**Tags:** release, ci
**Date:** 2026-12-12

### Finish compound before you call a branch ready
**Pattern:** Features merged with their plans still in the tree and no lesson, while validation passed.
**Rule:** Promote the missing facts, remove the feature's design and plan, and run `vibe-spec validate --strict` and `vibe-spec check-drift --pre-merge` on the final tree.
**Tags:** spec, release, feature.compound
**Date:** 2026-11-03

### Validate and query after every spec or plan edit
**Pattern:** Edits left a stale `updated:`, notes over 60 lines, an absolute `Spec:` path, and a plan the query read as empty.
**Rule:** Bump `updated:`, run `vibe-spec validate --strict`, then `vibe-spec plan --feature <name>`, and check the task count. Write `Spec:` paths relative to the repository. Cite another feature's unit as `<feature> unit-n`.
**Tags:** spec, planning, docs, strategy.spec, feature.plan
**Date:** 2026-11-29

### Check exact plan text against the tests that bind it
**Pattern:** Plans dictated text that broke a size budget and fixtures that failed at an earlier stage.
**Rule:** Before a plan is approved, try its exact text and each intermediate stage against the existing tests and shellcheck.
**Tags:** planning, feature.plan
**Date:** 2026-10-14

### A must-fix finding is fixed in its own task
**Pattern:** A finding marked must-fix was parked and came back as the branch's only Critical.
**Rule:** Fix what a rule requires in the task's own review loop. Defer only polish.
**Tags:** review, process
**Date:** 2026-10-13

### A skill description must name the small work it covers
**Pattern:** A skill passed every design prompt and missed "just fix it" until its description named small fixes.
**Rule:** Put the smallest trigger in the description, in the user's words. The agent chooses from that text alone; the body cannot repair a miss.
**Tags:** skills, docs
**Date:** 2026-10-14

### A setting written is not a setting honoured
**Pattern:** vibe wrote a host option into the project settings for months. The host reads it from user settings only, and `doctor` accepted the file as proof.
**Rule:** Prove delivery from the host's captured request, once per scope you write to. A file that vibe wrote proves nothing.
**Tags:** installer, verification
**Date:** 2026-12-24

### A reviewer CLI runs the change it reads
**Pattern:** With the documented disable flags set, a reviewer CLI still loaded files and config from the hostile copy, and one ran the change's code and read the stored login.
**Rule:** Treat every file, name and config in the copy as executable input. A documented disable flag does not prove isolation: probe each host with hostile fixtures against a mock model, and keep the probe as a test.
**Tags:** review, hosts, guards
**Date:** 2026-12-24

### Unknown is not unchanged
**Pattern:** The status screen read "Git did not answer", "too many files to check" and "the folder went silent" as "nothing changed", and asked for approval of work that was still moving. Reviews found it four times, in four places.
**Rule:** Give a value that can be missing its own state, and carry it to the last line that prints it. Never fall back to zero, clean, still or the last good answer without saying so. Test each source with a failure, a timeout and a limit.
**Tags:** cli, review, tests, feature.verify
**Date:** 2026-12-25

### Test a published step by failing each command in it
**Pattern:** Posting instructions passed three reviews, yet a missing `sha256sum` compared empty with empty and sent text nobody had seen.
**Rule:** Treat a shell block in a skill as code. Run it against stubs that fail one command at a time. Assign a value before you compare it, so that a failure stops the block.
**Tags:** skills, review, safety, bash
**Date:** 2026-12-25

### Name the state in which a guarantee is false, then test it
**Pattern:** "This copy is exactly that commit" held for edits and untracked files, and was false in a sparse checkout.
**Rule:** For a claim that others will trust, list the ways Git or the host can make it untrue (sparse, submodules, filters, replace refs, HEAD moving) and test or document each.
**Tags:** git, review, guards
**Date:** 2026-12-25

### Review a direction as a whole, from two sides
**Pattern:** Each plan had passed its own review. Two fresh reviewers then read spec, designs and plans together and found a missing end, a wrong base and a build order that would show last whether agents follow the skill.
**Rule:** Before you ask for approval of a direction or a large plan, give the whole package to two agents that wrote none of it. One checks it against the user's literal words, one asks what can go or come later and how early you learn that it works.
**Tags:** strategy.spec, feature.plan, planning, review
**Date:** 2026-12-29

### Do not make the ship review wait for a later step
**Pattern:** A review with no findings ended `human_needed` twice. It could not run the check command, and the plan left spec edits to the wrap-up, which only starts after the review.
**Rule:** Before the review, write each check result into the plan with its commit. Name the steps that come after the gate when you ask for approval, so that one answer also covers `human_needed` for them.
**Tags:** review, planning, feature.verify, feature.plan
**Date:** 2026-12-30

### A dogfood proves only what the session loaded
**Pattern:** After a reinstall at the same version, Claude kept the cached plugin, and an open session kept the old agent text. A dogfood of new builder rules ran the old ones.
**Rule:** Before you count a real run as proof, check what it ran: compare the installed files with the branch, start a new session, or have the agent quote the rule under test.
**Tags:** process, install, agents, testing

### A workflow skill names every cursor move it needs
**Pattern:** `quick` left its cursor moves to the orders in `flow`. It never said to set `quick.verify`, and its reviews passed the gap.
**Rule:** When you write or change a workflow skill, walk it state by state as an agent that loaded only that skill. Every move has its command in the text.
**Tags:** skills, flow, feature.verify
**Date:** 2026-12-31

### Say which folder is the project before you resolve a path

**Rule:** A checkout, a spec root below the Git top level, a stored branch and the server's working directory can name different folders. For each path rule, pick one with one shared function, and test a case where they differ.

**Tags:** spec, paths, testing

### Run the lint job's own commands before a push

**Rule:** A passing test suite and clippy do not cover formatting. Before a push, run `cargo fmt --all --check` or the repository's lint script, also when a builder reports green.

**Tags:** ci, testing, process

### An error message is untrusted text too

**Rule:** A subprocess error can carry a file name that the change chose. Before you put any output of a tool into a prompt, fence it like the change itself, on the failure path as well as on success.

**Tags:** review, security, prompts
