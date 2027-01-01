---
type: lessons
description: Writing tests and reading their results.
applies: [crates/*/tests/**, tests, crates/vibe-core/src/testscratch.rs, crates/vibe-core/src/testpriv.rs, scripts/*.test.sh]
updated: 2027-01-01
---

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

### Use the shared helpers to write and spawn test executables
**Pattern:** Linux CI failed with `Text file busy` when one thread wrote a binary while another spawned.
**Rule:** Write test executables with `write_exec` and `copy_exec`, and run them through the shared spawn helpers. Link the built binary when only its path matters.
**Tags:** tests, rust, ci
**Date:** 2026-11-02
