---
type: lessons
description: Install, uninstall, host adapters and hooks.
applies: [install.sh, crates/vibe/build.rs, crates/vibe/payload, crates/vibe/src/adapters, crates/vibe/src/cmd, crates/vibe/src/hookengine, crates/vibe/src/hooks_json.rs, crates/vibe/src/links.rs, crates/vibe/src/translate, crates/vibe-flow/src/hook.rs, flow/reference]
updated: 2027-01-01
---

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

### Separate credentials need separate placeholders
**Pattern:** Two imported servers with different `API_KEY` values both became `${API_KEY}`.
**Rule:** Reserve a placeholder against the input, the store and earlier allocations. Report and skip a target that cannot use the new name.
**Tags:** config, security
**Date:** 2026-11-02

### A setting written is not a setting honoured
**Pattern:** vibe wrote a host option into the project settings for months. The host reads it from user settings only, and `doctor` accepted the file as proof.
**Rule:** Prove delivery from the host's captured request, once per scope you write to. A file that vibe wrote proves nothing.
**Tags:** installer, verification
**Date:** 2026-12-24

### A dogfood proves only what the session loaded
**Pattern:** After a reinstall at the same version, Claude kept the cached plugin, and an open session kept the old agent text. A dogfood of new builder rules ran the old ones.
**Rule:** Before you count a real run as proof, check what it ran: compare the installed files with the branch, start a new session, or have the agent quote the rule under test.
**Tags:** process, install, agents, testing
