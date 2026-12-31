---
type: decision
updated: 2026-12-31
---

- **D44 — Layered spec layout.** `docs/spec/` = root hubs (`product`, `tech`, `design`, `plan`; `lessons.md` kept) + kind folders created on demand (`contexts/`, `areas/`, `flows/`, `concepts/`, `platform/`, `tech/`, `decisions/`, `questions/`, optional `parts/<part>/`). Lowercase-kebab unique names (a context's `README.md` excepted), relative markdown links, typed frontmatter (`code:` on contexts and areas, `applies:` on tech), hub ≤150 lines, note ≤200; over budget splits, never trims. A hub may hold short content of its own under the fixed headings `vibe spec init` seeds; longer content moves to a note.
  - **Amended 2026-12-31.** Lessons may also live in topic files `lessons/<topic>.md`, at most 8 and with no folder inside; `lessons.md` keeps those that apply everywhere. Lesson files are exempt from the note limit. **Status:** not built ([design](../../superpowers/specs/2026-12-28-compound-knowledge-design.md)).
