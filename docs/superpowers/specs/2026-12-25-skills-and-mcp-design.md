# Skills, plan tools and wrap-up — design

Status: proposed, waiting for the maintainer. Nothing is built.

## Context

**Serves:** milestone M1 "Honest and light", and the open question [what still keeps agents off vibe](../../spec/questions/adherence-follow-ups.md).

**Constrained by:** D12 (orders live in the skill), D27 (only the writer moves the cursor), D45 (Superpowers first), D46 and D56 (promotion and rules), D48 (projection and ownership), D55 (spec tools), D59 (a request is its approval), D60 (every slot has a built-in fallback), D63 (behaviour changes need an eval).

**Not in this design:** a `debug` skill, merging skills, the status screen, the review gate checks, and any work in other repositories.

## What was measured

Run on `main` at `1d203df` on 2026-12-25, unless marked "read".

| Finding | Evidence |
|---|---|
| The MCP server is too large to register as it is | 29 tools, 224,060 bytes on the wire. Names, descriptions and input schemas alone are 48,592 bytes |
| Its descriptions do not help an agent choose | All 29 start with the same paragraph about launch selectors |
| Ticking works, but is hard to get right | One tick needs a status call, the right file's revision and `expected_revision`. A wrong field name gives "arguments do not match the tool schema" and names no field |
| `status` gives counts only | An agent must read the whole plan to see step text |
| `spec_feature` can also delete a feature's documents | `close` runs `promote --done`; the caller sets `confirm` itself |
| Claude Code takes a server from a plugin | A probe plugin with `.mcp.json` was listed as `plugin:vibeprobe:vibe`. The connection was not tested |
| Wrap-up can be skipped | `feature.verify` to `feature.compound` to `idle` passed with no receipt, lesson or promotion |
| Finished documents stay on `main` | `check-drift --pre-merge` fails on five files. Four belong to finished work and `do-it-anywhere` is still open, according to the round-two proposal (not rechecked) |
| Nothing asks for a simplify pass | No skill, order or code mentions one |
| `spec` and `quick` disagree | `spec` sends a small feature to brainstorming first; `quick` and D59 say to finish it (read) |
| `spec` and `strategy` compete | Both descriptions claim requirements and decisions (read) |
| Wrap-up asks twice | After ship approval, `spec` wants another yes for shape changes the approved design already declared (read) |
| The `AGENTS.md` block says to use vibe, but not which skill fits which request | read: it names only `vibe` |
| Without the skill, an agent gets no help choosing | The block points to `vibe flow orders`. At idle that prints four state names to pick from, with no meaning |
| One instruction template is not used | `flow/reference/templates/agents-global.md` is read by tests only. It still says that vibe has two skills |
| The reviewer fallback rule is written out in three skills | `flow`, `quick`, `review` (read) |

## 1. Plan tools over MCP

`vibe spec mcp --stdio` stays as it is. `vibe spec mcp --stdio --agent` serves two tools from the same server code:

| Tool | Does |
|---|---|
| `plan_show` | Without a feature: the features and their counts. With one: file paths, each task with its step text, and the next open step |
| `plan_tick` | Ticks or unticks one step, or a whole task. Takes the step's text as a check, reads the revision itself, and returns the next open step. Ticking twice is not an error |

- Neither tool approves a gate, moves the cursor, writes other text or closes a feature.
- Both take an optional `checkout`, because a host starts the server once and an agent may move to a worktree.
- A refusal names the wrong field and the allowed values.
- Target: the tool list is under 6 KB.

**Alternatives.** Registering all 29 tools costs every host without deferred tools about 48 KB per session. Registering only `spec_feature` costs about 7 KB, but keeps the revision step and `close`.

**Registration.** `vibe install` registers the server under the name `vibe`.

| Host | Way in | State of proof |
|---|---|---|
| Claude Code | `.mcp.json` in the plugin | listed by the real CLI |
| Codex, Droid | in the plugin if the host reads it, else the config block vibe already writes | to check against the real CLI first |
| OpenCode, OMP | OpenCode: the shim's MCP hook. OMP: owned key in `mcp.json` | code path exists for store servers |
| Hermes | marked block in `config.yaml` | code path exists for store servers |

- An existing `vibe` server that vibe did not write is kept and reported.
- `vibe install --no-mcp` leaves it out, and the choice is remembered. `doctor` reports it, `uninstall` removes it.
- If a host cannot be checked here, the report says so.

## 2. Skills

The eight skills stay. Each gets one clear entry sentence and loses what another skill owns.

| Skill | Change |
|---|---|
| `vibe` | The only routing table. Adds the pairs agents confuse: `quick` or `flow`, `strategy` or `spec`, `flow` or `task`, each with one deciding question |
| `spec` | Description covers design and plan documents, notes, validation and health. Requirements and decisions go to `strategy`. The rows for bugs and small features point to `quick` |
| `strategy` | Keeps requirements, decisions, direction and milestones |
| `flow` | The feature paragraph becomes numbered steps. Orders stay in place (D12) |
| `quick` | Gains the simplify step. The fallback rule becomes a link to `review` |
| `review` | Only home of the fallback rule |
| `task`, `config` | Shorter; no change in meaning |

**Deciding questions:** Did they ask for the change itself, or for a plan first? Does it change a rule, or a document that follows the rules? Does the work need its own folder?

**When to use vibe, outside the skills.** The instructions `vibe install` writes get the same answer, so an agent has it before it loads anything:

- *The `AGENTS.md` block* gains four short lines: do it now is `quick`; plan first, or continue, is `flow`; change a rule is `strategy`; check finished work is `review`. It stays short, and one test keeps it in step with the table in `vibe`.
- *`vibe flow orders` at idle* says what each choice is for, so the block's fallback works without the skill.
- *The house rules* stay as they are. They have 293 of 300 allowed words (D58) and already send agents to `vibe`.
- *`agents-global.md`* is removed, and its tests move to the texts that ship.
- `vibe install` needs no new command. An existing repository gets the new block when `vibe install --local` runs again.

**Tests first** stays the default for task work, in one wording used by `flow` and `quick`: write the test, see it fail for the expected reason, write the least code that passes, run it again. Docs, config and generated files need a check instead. If a test cannot come first, the report says why.

**Ticking:** the session that saw a step's check pass ticks it with `plan_tick`. Without MCP it uses `vibe spec feature task`. Workers do not tick.

**Bundled skills.** Orders name a job; the agent uses the host's skill when it has one.

| Job | Skill | Without it |
|---|---|---|
| Simplify, always | `simplify` | short checklist printed by vibe |
| Try the change in the real app, when it has a visible surface | `run` | run the command by hand |
| Security pass, when it touches sign-in, secrets, permissions or untrusted input | `security-review` | the review rubric's security line |

`code-review` is not called: `vibe review` already does that job independently, and a second review costs money.

## 3. Simplify and wrap-up in the flow

Build this after `claude/round2-s1-fixes` merges.

**Simplify.** Order: tests pass, simplify, tests again, review.

- `vibe flow simplify start` lists the changed files and prints the checklist. `vibe flow simplify done` runs the repository's check and writes a receipt for exactly those files.
- `feature.impl` to `feature.verify` and `quick.fix` to `quick.verify` need that receipt. Changes to docs or lockfiles alone are exempt.
- After review findings, a new pass covers only what changed since the last one.
- **Limit:** the receipt proves that a pass was declared and the checks passed. It cannot prove that the agent looked hard.

**Wrap-up.** Ship approval stays with the maintainer. After it, one command does the rest:

`vibe flow compound --lesson <file> | --no-lesson "<reason>"`

1. Stops if the review receipt is missing, old or not `passed`, or if plan steps are open without a recorded reason.
2. Checks that the declared shape changes are in the spec. The agent writes that text; anything undeclared still needs a yes.
3. Adds the lesson, refreshes the active rules, removes the feature's documents and returns to `idle`.

- It can be run again after an interruption.
- `idle` stays reachable from everywhere as the way out. Leaving `feature.compound` that way is recorded as unfinished, and `vibe flow status` says so.
- In `quick`, the same lesson choice is made when verify passes.
- Pushing, merging and pull requests still need their own request.
- The four finished documents on `main` are cleaned up once, after checking that their facts were promoted.

## Decisions that change

| Decision | Change |
|---|---|
| D55 | A small agent profile with two plan tools stands beside the 29 tools |
| D48 | The installer registers vibe's own MCP server, with an opt-out |
| D46, D56 | Wrap-up runs as one command after ship approval; declared shape changes need no second yes |

`tech/spec/spec-projects-mcp.md` says harness MCP configuration is not included. That line changes too.

## Order and overlap

| Step | Needs |
|---|---|
| A. Plan tools and registration | nothing. Inside a `vibe task` workspace they work once `claude/round2-s4-status` fixes the plan location |
| B. Skill text | A, because the text names `plan_tick` |
| C. Simplify and wrap-up | `claude/round2-s1-fixes` merged |

S4 also plans a plan reader (`crates/vibe-spec/src/progress.rs`). `plan_show` should reuse it, or S4 reuses this one, whichever lands first. This work does not touch `hook.rs`, `hookengine/` or `workspace/`.

**For S1:** this repository loads vibe from the plugin and from its own `.claude/`. The session start text arrived twice and every vibe skill was listed twice.

## Proof

- MCP: tool list size, a tick from a plain repository and from a worktree, a stale step text, two ticks at once.
- Registration: install, doctor and uninstall per host; a foreign `vibe` server survives.
- Skills: the existing lint and template tests, plus the eval cases (D63). An eval run costs money, about $4 to $7 by an earlier estimate, and needs its own yes.
- Flow: the skipped wrap-up above becomes a failing test first; an edit after simplify is refused; a killed wrap-up completes on the second run.
