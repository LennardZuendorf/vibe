---
type: decision
updated: 2026-12-31
---

- **D52 — One product, four concerns.** Vibe is one product with one CLI. Memory, Flow, Steering and Tasks are concerns inside it, kept apart by narrow interfaces, not by install boundaries. This supersedes the independence half of D18 (each tool a whole product), the file-only coupling of [D20](d20-contracts-are-the-only-coupling.md) between concerns, and the per-tool plugin and release-train framing of D37 and D38.
  - **Survives.** Committed memory is readable by any agent or none. Versioned contracts bind persisted formats and the host boundary. Degrade, never break. The writer is the gate.
  - **Seams.** A concern is a module with a small interface and its own tests. Calls between concerns are ordinary calls; contracts stay where a file or a host is on the other side.
  - **Hosts.** A supported host has an adapter and a capability matrix. Supported: Claude Code, Codex, OpenCode, Factory Droid, Hermes and OMP. Hosts differ in what they can do, and the matrix and `vibe doctor` name each gap. **Amended 2026-12-23 (owner):** Factory Droid, Hermes and OMP were listed as frozen; they are supported. OpenClaw stays deferred.
  - **Vocabulary.** Part and tech notes say "tool" where this decision says "concern": spec is Memory, flow is Flow, instruct is Steering, cli is Tasks and the front door. Those notes follow this decision until they are next edited.
  - **Mechanics.** Packaging and release mechanics follow from this decision and are designed in the installer slice ([#113](https://github.com/LennardZuendorf/vibe/issues/113)).
  - **Amended 2026-12-31.** Lessons get their own skill, `memory`, inside the Memory concern, beside spec. It is no fifth concern. "Memory" as a skill means lessons for now. **Status:** not built.
