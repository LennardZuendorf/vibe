---
type: lessons
description: Reading, writing and rewriting files, paths and git output.
applies: [crates/vibe-core/src/fs.rs, crates/vibe-core/src/dirs.rs, crates/vibe-core/src/scope.rs, crates/vibe-core/src/markers.rs, crates/vibe-spec/src, crates/vibe/src/git.rs, crates/vibe/src/paths.rs, crates/vibe/src/store, crates/vibe-flow/src/paths.rs]
updated: 2027-01-01
---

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

### Say which folder is the project before you resolve a path

**Rule:** A checkout, a spec root below the Git top level, a stored branch and the server's working directory can name different folders. For each path rule, pick one with one shared function, and test a case where they differ.

**Tags:** spec, paths, testing
