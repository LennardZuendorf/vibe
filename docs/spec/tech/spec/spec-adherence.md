---
type: tech
applies:
  - "crates/vibe-spec/**"
  - "docs/spec/**"
  - "docs/superpowers/**"
updated: 2027-01-01
---

# Adherence checks

All warn-first, one SF-number each: layout allowlist (root hubs + `README.md`/`AGENTS.md`/`lessons.md`,
`lessons/<topic>.md` (at most 8 files, no folders),
kind folders `contexts|areas|flows|concepts|platform|tech|decisions|questions`
(`contexts/<context>/*.md`, root only, no loose or deeper file),
`parts/<part>/` with the same kinds except `contexts`, `features/<name>/{product,tech,design,plan,research}.md`,
`archive/<name>/**`, `quick/<slug>.md`, `templates/**`, and
`docs/superpowers/{specs,plans}/*.md` — anything else fails); budgets
(hub ≤150, note ≤200; a context README is a note); link resolution; unique
names; typed frontmatter with `code:` on contexts and areas (form only, a path
need not exist) and `applies:` on tech; a capability declares no `code:` and
sits beside its context's `README.md`; `code:` and `applies:` take a list or
one comma-separated line; every kind note
reachable from a hub; required feature files present; frontmatter
`type/scope/children/updated` complete and enum-valid; every `children:`
path exists and every branch doc backlinks its parent; feature folder
name needs no plan row; `updated:`
bumped by the commit that changes the note — the previous version's stamp
must move, a stamp already naming the commit day needs none, and a note a
commit adds keeps its author's stamp; a squash merge dates its commit with
the merge day, so a date gap proves nothing; grammar (≥1 scenario per
requirement, WHEN and THEN present, SHALL/MUST word-bounded).

Shipped (F17): SF24 requirement population, SF25 scenario WHEN/THEN,
SF26 frontmatter values, SF27 children and backlinks, SF29 freshness against git, and on layered roots
(a root hub declares `type: hub`) SF30 allowlist, SF31 budgets, SF32
names, SF33 typed notes (`context`, `capability`, `code:`, `applies:`), SF34 hub reachability;
in both layouts SF35/SF36 check `docs/superpowers/` names and each
plan's `**Spec:**` path. SF28 (a plan row per feature folder) is retired:
its id stays accepted in `.vibe/spec.json` and never fires. `trace` reads units from fallback feature plans
only; superpowers plans carry no unit ids.
`trace` refuses on zero units (exit 1, nothing on stdout). A shallow clone skips commit citations (`history: none`, stderr note) unless `--since` names a reachable ref. Any word-bounded `<feature>/<n>` token counts as a citation, including path fragments under `tests/`.

`vibe-spec trace [--since <ref>]`: cross-references `<name>/n` unit
citations from `git log` and `tests/**` against the plan, reporting
uncited units and orphan citations — a plan row nothing ever touched, or
a commit that cites a unit that does not exist.
