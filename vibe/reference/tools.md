# vibe tools: MCP and CLI

Both read and write the same files, so you can change from one to the other at any time.

## Which one to use

- **Plans: MCP first.** Your host may add a prefix, so look at the end of the name: `spec_plan`,
  `spec_tick`. If your host loads tools on demand, search once for `spec_plan`. Some hosts show the
  server as a command instead of tools: use the CLI there.
- **CLI otherwise.** No vibe tool in the list, or the server does not answer: use the command.
- **A refusal is an answer.** Fix the cause it names. Do not try the other way to get past it.

## Plans, specs and lessons

| Job | MCP tool | CLI |
|---|---|---|
| List the plans and their progress | `spec_plan` `{}` | `vibe spec feature status` |
| Show a plan, its steps and the next one | `spec_plan` `{feature}` | `vibe spec feature status <feature>`, then open the plan file |
| Tick a plan step | `spec_tick` `{feature, task, step, step_text}` | `vibe spec feature task <feature> --id "Task 2" --step 1 --done --expect <revision>` |
| Find lessons for an area | | `vibe spec lessons-for <tag>`; an unknown tag lists the real ones |
| Check the spec | | `vibe spec validate --strict`; skip it in a repository without specs |
| Find leftovers before a pull request | | `vibe spec check-drift --pre-merge` |
| Print the spec root | | `vibe spec root` |
| List the spec files | | `vibe spec list-specs` |

Read and edit spec notes as normal files.

## Work state, reviews and setup

| Job | Command |
|---|---|
| See where the work is and what to do | `vibe flow status`, then `vibe flow orders` |
| Move the cursor | `vibe flow state set <state> [<feature>]`; add `--confirm` only after the user approved that gate |
| Get the prompt for a worker | `vibe flow dispatch` |
| Ask if a file may be written now | `vibe flow policy decide <path>` |
| Simplify before verify | `vibe flow simplify`, then `vibe flow simplify done --check "<test command>"` |
| Review and record the receipt | `vibe flow review --record`; the `review` skill has the rest |
| Refresh the active rules | `vibe flow render active-rules --write`; it needs an `AGENTS.md` and adds its block there |
| Wrap up a feature or quick work | `vibe flow compound --lesson <file>` or `--no-lesson "<why>"`; `--dry-run` previews |
| Promote by hand, only where `compound` does not apply ([spec](../../spec/SKILL.md#wrap-up)) | `vibe spec promote <feature> --dry-run`, `vibe spec promote <feature> --done` |
| Task workspaces | `vibe task list --json`, `vibe task status <id> --json` |
| Setup, drift and health | `vibe config status`, `vibe config sync`, `vibe doctor` |

## Tick a plan step

1. Show the plan. It gives the task ids, the step numbers and the step texts.
2. Do the step and see its check pass in this session.
3. Tick that one step with its number and text. The answer names the next open step.

**Who:** the session that conducts the flow. A worker reports its result and does not tick.
**When:** after each step, not all at the end. If a check fails later, untick the step.
Superpowers keeps its own task list. Tick the plan as well: only the plan survives the session.
**Untick:** `spec_tick` with `done: false`, or the CLI command with `--undone` in place of `--done`.

With the CLI, `--expect` is the plan file's revision: the last field of its `source` line in
`vibe spec feature status <feature>`. Each tick prints the next one.

| Refusal | Do this |
|---|---|
| `step_text_mismatch` | The plan changed. Show it again and use the new number |
| `revision_changed` | Read the status again and repeat the tick |
| `task_form_unsupported` | The plan keeps its status in a table. Edit that cell |
| `no_spec_root` | Wrong folder, or a repository without specs. Never create a root to get past it |

## In a worktree or another folder

The MCP server starts once, in the folder where the host started. If you work anywhere else, pass
`checkout` with that folder's absolute path in every call. With the CLI, change into the folder, or
put the option before the command: `vibe spec --checkout <dir> feature status`. For the cursor use
`vibe flow --root <dir> status`. `vibe spec --root` names a spec root, not a repository.

In a `vibe task` workspace the folder is the workspace root, never a repository worktree inside it.
This holds for `checkout` and for the CLI. From a worktree, the plan list is empty and there is no
error.

## Never

- Cross a gate, or pass `--confirm`, on your own judgement.
- Run `promote --done` before `feature.compound`: it deletes the design and the plan. The one
  exception is the wrap-up by hand in [spec](../../spec/SKILL.md#wrap-up).
- Edit `.vibe/run/flow/state.json`, or tick a step whose check you did not see pass.
