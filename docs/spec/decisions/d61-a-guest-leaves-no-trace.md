---
type: decision
updated: 2027-01-02
---

# D61 — A guest leaves no trace

**Decision:** in a repository that has not adopted vibe, vibe writes nothing of its own.

- *Where state lives.* Notes about the repository, lessons and decisions live in your own
  store, keyed by the git remote. A repository without a remote is keyed by its git
  directory, so its worktrees share one key. The cursor and review records belong to one
  checkout on one machine: they live in the state dir, never in the store.
- *Whose rules.* The repository's own instructions decide how code is written. vibe
  decides how work is run.
- *What a guest may write.* The requested change, and nothing else. No `.vibe/`, no spec
  tree, no entry in an ignore file. Autopilot worktrees sit outside the repository.
- *Adoption.* `adopt` moves that state into the repository. It happens only when you
  ask for it.

**Why:** most repositories are not yours to change. A tool that must be set up first is
absent in exactly the places where you need it.

**Instead of:** requiring `vibe install --local` or `vibe spec init` before vibe is
useful.

Amends [D21](d21-vibe-is-the-per-repo-directory.md) and
[D49](d49-the-spec-root-stays-the-durable-owner.md): both hold for adopted repositories.
Amends [D42](d42-global-spec-space-v0-5.md): the store also holds memory per repository.
Amends [D56](d56-the-spec-is-context.md): a missing spec root means guest mode.

**Status:** planned for M2, memory and resume for M3. Today `vibe review` and the cursor
still write `.vibe/run/` into the repository.

**Amended by [D65](d65-task-runs-end-to-end.md):** one exception, decided by the maintainer: the design and plan of a task are local files in `docs/superpowers/`. The agent adds that folder to the clone's own `.git/info/exclude`. They are never committed there, and shared ignore files stay untouched.

**Amended by [D69](d69-instruct-injects-root-rules.md):** D69 separates "vibe set up without a spec" and "global spec outside the repository" from guest. This no-footprint rule still covers every repository that has not adopted vibe.
