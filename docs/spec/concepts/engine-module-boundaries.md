---
type: concept
updated: 2026-12-29
---

# Engine Module Boundaries

**Planned (D66):** `vibe-flow` still names workflow states in its hooks, injection and status code.

`vibe-core` is `publish = false`, internal-only, and holds every shared
primitive: root resolution, atomic writes, marker grammar, layered JSON
config, hook-input parsing, peer probe, contract types, ledger.
The sole tool-crate edges are central `vibe -> vibe-spec` and `vibe -> vibe-flow`, enforced by the workspace
graph test. Core primitives stay spec-free; the shared spec application API owns
spec behavior, while CLI and MCP adapters own parsing/transport.
Outside the explicit central spec adapter, no module names a state, a spec
path, or a channel outside its own tool. `vibe-flow` names no workflow state either: it reads
the role and the driver of a state from the machine data. The facts of a task and its phase live
in `vibe`, which links both engines. Two
orders are pinned by test: repo-root resolution in core (`CLAUDE_PROJECT_DIR`
→ `VIBE_ROOT` → upward search for `.vibe/`/`.git` → cwd) and spec-root
discovery in `vibe-spec` (`--root` → env → config → `docs/spec/` → `.spec/` <!-- literal -->
→ walk up to `.git`). How behaviour is pinned: [tech-rust.md](../tech/rust.md).
