---
type: decision
updated: 2026-12-31
---
- **D42 — Global spec space (v0.5).** `~/.config/vibe` is the per-user space. Cross-repo discovery is registry-only, through the vibe-spec project registry (`<store>/spec/registry.json`): never disk scans. `vibe space` keeps its meaning as the global user space.

- **Amended by [D61](d61-a-guest-leaves-no-trace.md).** The store also holds memory per repository, keyed by git remote. "Repo wins" and "never disk scans" stand. `vibe space` was never built and is no longer planned under that name.

- **Amended by [D64](d64-one-status-screen.md).** The state dir also holds a disposable list of folders where a cursor moved. "Never disk scans" stands.

- **Amended by [D65](d65-task-runs-end-to-end.md).** `<store>/workspaces.json` is no registry any more; only `vibe doctor` reads it, for one release. Nothing merges the global lessons library (`<store>/spec/lessons.md`) any more: only `vibe task start` ever read it, and `vibe spec lessons-for` does not. `space lessons promote|edit` stays open (#46).
