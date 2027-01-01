---
type: lessons
description: Locks, child processes, transactions and MCP replies.
applies: [crates/vibe-core/src/lock.rs, crates/vibe-spec/src/mcp, crates/vibe-spec/src/mcp.rs, crates/vibe-spec/src/transaction.rs, crates/vibe-spec/src/reconcile.rs, crates/vibe/src/exec.rs, crates/vibe/src/store]
updated: 2027-01-01
---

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
