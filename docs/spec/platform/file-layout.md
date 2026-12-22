---
type: platform
updated: 2026-12-22
---

# File Layout

```text
vibe/
├── crates/{vibe,vibe-core,vibe-spec,vibe-flow,vibe-parity}/   # vibe-parity goes in M1
├── crates/vibe/payload/   # plugin files embedded in the binary, per agent family
├── vibe/ spec/ flow/ strategy/ quick/ review/ tasks/ config/   # the shipped skills
├── flow/{state-machine.json,content/}   # machine, policy and injected text
├── flow/{engine,scripts,bin}/           # JS engine and shell twins, go in M1
├── contracts/   # schemas, golden fixtures, run.sh
├── oracles/     # frozen predecessors, go in M1
├── eval/        # skill activation today; the eval system from M1
├── tests/       # suites, lints and the parity corpus
├── docs/spec/   # this repository's memory
├── .agents/skills/   # links to the skill folders
└── install.sh   # fetches and verifies the release
```

## What a repository receives

- **`vibe install --global`:** nothing in the repository.
- **`vibe install --local`:** a managed `AGENTS.md` block, the ignore line for `.vibe/run/`, and the host's project-scope plugin entry. `vibe spec init` adds the spec tree when you ask for it.
- **At run time:** `.vibe/run/` holds the cursor, evidence, reviews and payloads. It is never committed. A guest repository will not get it ([D61](../decisions/d61-a-guest-leaves-no-trace.md), planned for M2).

## What your machine holds

The store `~/.config/vibe/` holds shared instructions, MCP servers, skills and registries. State under `~/.local/state/vibe/` records what vibe installed ([global store](../tech/cli/cli-store.md)).
