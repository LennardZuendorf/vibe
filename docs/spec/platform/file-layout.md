---
type: platform
updated: 2026-12-29
---

# File Layout

**Planned (D61, D65):** `tasks/agents/`, the task facts and the run folder outside a guest repository are not built. Today `.vibe/run/` is written everywhere.

```text
vibe/
├── crates/{vibe,vibe-core,vibe-spec,vibe-flow}/
├── crates/vibe/payload/   # plugin files embedded in the binary, per agent family
├── vibe/ spec/ flow/ strategy/ quick/ review/ tasks/ config/   # the shipped skills
├── spec/agents/ tasks/agents/   # the six subagents
├── flow/{state-machine.json,content/}   # machine, policy and injected text
├── contracts/   # schemas, golden fixtures, the test validator
├── eval/        # skill activation today; the eval system from M1
├── tests/       # suites, lints and literal behaviour transcripts
├── docs/spec/   # this repository's memory
├── .agents/skills/   # links to the skill folders
└── install.sh   # fetches and verifies the release
```

## What a repository receives

- **`vibe install --global`:** nothing in the repository.
- **`vibe install --local`:** a managed `AGENTS.md` block, the ignore line for `.vibe/run/`, and the host's project-scope plugin entry. `vibe spec init` adds the spec tree when you ask for it.
- **At run time:** in an adopted repository, `.vibe/run/` holds the cursor, task facts, evidence, reviews and payloads. It is never committed. A repository that has not adopted vibe gets none of it: the same files lie in vibe's state folder ([D61](../decisions/d61-a-guest-leaves-no-trace.md)).
- **During a task:** the design and the plan lie in `docs/superpowers/` of the checkout, in every repository. An adopted repository commits them, and `vibe task finish` removes them. A guest never commits them: `vibe task start` adds `/docs/superpowers/` to the clone's `.git/info/exclude`, and `finish` leaves the files.

## What your machine holds

The store `~/.config/vibe/` holds shared instructions, MCP servers, skills, registries and the private specs of projects registered there. State under `~/.local/state/vibe/` records what vibe installed, where cursors moved, and the run files of guest repositories ([global store](../tech/cli/cli-store.md)).
