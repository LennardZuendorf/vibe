# Skills, plan tools and wrap-up — design

Status: proposed, waiting for the maintainer. Nothing is built. Plan for parts 1 and 2: [skills-and-mcp](../plans/2026-12-25-skills-and-mcp.md).

## Context

**Serves:** milestone M1 "Honest and light", and the open question [what still keeps agents off vibe](../../spec/questions/adherence-follow-ups.md).

**Constrained by:** D12 (orders live in the skill), D27 (only the writer moves the cursor), D45 (Superpowers first), D46 and D56 (promotion and rules), D48 (projection and ownership), D55 (spec tools), D59 (a request is its approval), D60 (every slot has a built-in fallback), D63 (behaviour changes need an eval).

**Not in this design:** a `debug` skill, merging skills, the status screen, the review gate checks, and any work in other repositories.

## What was measured

Run on `main` at `1d203df` on 2026-12-25. Three read-only audits did most of it; the rows marked * were repeated by hand.

| Finding | Evidence |
|---|---|
| The server works on all six hosts but nothing registers it | Each real host CLI connected to it in an isolated home, with no paid call |
| 29 tools are too many * | 224,060 bytes on the wire; names, descriptions and input schemas are 48,592 bytes |
| Descriptions do not help an agent choose * | All 29 start with the same paragraph. The server sends no instructions and calls itself `rmcp` |
| A wrong argument is not named * | Always "arguments do not match the tool schema" |
| Parallel ticks fail for no reason * | Two agents, two different tasks, 20 ticks: 10 refused with "registration changed" |
| A tick can hit the wrong box | `step: 4` ticked the box labelled "Step 3b"; the reply does not show the text |
| Some plans look empty * | A plan without `### Task <n>` headings reports 0/0 and no warning |
| `spec_validate` disagrees with the CLI | By default it reports 4 broken links on this repository; the CLI reports 0 |
| Read tools are marked destructive * | Only 2 of 29 tools carry a read-only hint |
| No skill says how or when to tick | The build order says "freeze docs/superpowers", although the policy allows ticks there |
| `spec` and `quick` disagree | `spec` sends a small feature to brainstorming first; `quick` and D59 say to finish it |
| `spec` and `strategy` compete | Both descriptions claim requirements and decisions |
| Wrap-up can be skipped * | `feature.verify` to `feature.compound` to `idle` passed with no receipt, lesson or promotion |
| Nothing asks for a simplify pass | No skill, order or code mentions one |

## 1. Plan tools over MCP

Agents get two tools. `vibe spec mcp --stdio --tools agent` serves them; without the flag the server keeps all 29 tools plus the new one.

| Tool | Does |
|---|---|
| `spec_plan` (exists, extended) | Without a feature: every feature with a plan, and its progress. With one: file paths, each task with its step numbers and texts, and the next open step |
| `spec_tick` (new) | Ticks or unticks one step. It takes the step's text as a check, needs no revision, and returns the next open step. Ticking twice is not an error |

- Neither tool approves a gate, moves the cursor, changes other text or closes a feature.
- Both take `checkout`, because a host starts the server once and an agent may work in a worktree.
- Lessons, validation, drift and promotion stay on the CLI. It is faster there, lists valid tags, and works in a read-only checkout.
- `spec_feature` is not in the agent set. It mixes reading, writing and deleting, and its schema form is one that some model APIs refuse.
- All tools get a description that starts with when to use them, correct hints, and errors that name the wrong field.

**Registration.** The server is called `vibe`. It ships inside the plugin for Claude Code, Codex, Droid and OMP, through the shim for OpenCode, and in vibe's config block for Hermes. No user config file is touched on the plugin hosts.

- **No opt-out flag.** Every host can switch a server off. Limit: on Codex the plugin-level switch is lost at a vibe upgrade.
- **A server of your own called `vibe`** wins on Codex, Droid, OpenCode and Hermes. Claude Code shows both, unless the command is identical. OMP was not tested with a different command.
- **OMP** shows the server as a shell command, not as single tools.

## 2. Skills

The eight skills stay.

- **One reference.** `vibe/reference/tools.md` lists each job with its MCP tool and its command, how to tick, and what to do in a worktree. The root skill has a short section that points to it. Other skills link to it and repeat nothing.
- **Ticking.** The session that saw a step's check pass ticks it at once. Workers do not tick. The build order says so.
- **No fixed tool prefix,** because each host adds its own. Every job also works without MCP.
- **Boundaries.** Requirements and decisions belong to `strategy`; `spec` covers documents that follow the rules. The bug, small-feature and typo rows in `spec` point to `quick`.
- **Which skill when.** The root skill gets one deciding question for each pair that agents confuse. `vibe flow orders` at idle says what each choice is for.
- **The `AGENTS.md` block stays as it is.** It has 198 of 200 allowed words, and the house rules have 293 of 300.
- **One spelling:** `vibe flow` and `vibe spec`.
- **Unused text goes:** `agents-global.md` is read by tests only.

## 3. Simplify and wrap-up in the flow

This part gets its own plan once [#292](https://github.com/LennardZuendorf/vibe/pull/292) is merged, because it changes the same gate code.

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
| D55 | A two-tool agent set stands beside the full set. `spec_plan` grows. A tick may name the step's text instead of a revision |
| D48 | `vibe install` also registers vibe's own MCP server |
| D46, D56 | Part 3 only: wrap-up runs as one command after ship approval |

## Known limits

- Every MCP read takes a lock file, so it fails in a read-only checkout. The CLI commands for lessons and validation work there.
- Plans inside a `vibe task` workspace are visible only after `claude/round2-s4-status` merges.
- A rebuild with the same version number does not refresh an installed Codex plugin. A release does.
- For global-first projects a read can update vibe's private store. The tools still count as read-only, because no project file changes.
