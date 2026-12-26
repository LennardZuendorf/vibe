---
type: area
code:
  - "crates/vibe/src/cmd/install.rs"
  - "crates/vibe/src/adapters/marketplace.rs"
updated: 2026-12-25
---

# What `vibe install` asks and keeps

Part of [Installer](installer.md).

## Hosts and questions

- No host flag selects detected hosts; a detected host without its CLI is a note, a flagged one an error.
- On a TTY, without `--yes` or `--claude-cloud`, it asks which detected harnesses to wire (unless a host flag or `--all` named them) and whether to write for this machine or this repository (unless a scope flag did). Outside Git it asks no scope question and uses the user scope; it still asks which hosts.
- `--yes` is exactly the prompt defaults (a test compares both trees). `--scope=user` and `--scope=global` are the one store.
- A CLI-less or disabled host is listed with its reason and cannot be picked; with none eligible it exits before writing.
- An interactive run then previews and asks `Install now? [y/N]`, also with one eligible host: only `y` or `yes` writes, and end of input cancels.

## What it keeps

- A plugin the host already listed before vibe stays yours: vibe does not record it, so `uninstall` leaves it.
- A plugin that vibe owns and the host's listing no longer shows is installed again.
- A dry run asks no host for its listing and plans from the records.
- `--only` narrows the manifest items; unselected plugins and their records stay.
- A failed plugin listing leaves that host's plugins pending: install plans nothing for them and says so, and `doctor` shows them as unknown.
- Skills publish under their frontmatter names (`tasks/` ships as `task`). OMP's package leaves out a skill the shared hub already shows, so each appears once.
