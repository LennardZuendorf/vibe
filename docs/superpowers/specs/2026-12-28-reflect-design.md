# Reflect: check a session against what vibe told the agent

## Context

**Serves:** `docs/spec/plan.md`, M1 "Measure first", and `docs/spec/questions/adherence-follow-ups.md`.

**Constrained-by:** D63 (behaviour is proven by evals), D61 (a guest leaves no trace), D58 (hooks make no network call).
One open conflict: `docs/spec/questions/tension-reflect-model-judge.md`.

## Intent

The maintainer wants to know why workflows do not behave as written in other sessions:
whether the agent loaded `vibe` first, took a task workspace when it should, delegated to
subagents and built with the superpowers skills.

**Goals**

- One requirements file per workflow. The pipeline and a local reflect use the same file.
- A model judges the session against it.
- A local reflect is optional, and ends in an anonymized report the user approves before it is sent.

**Non-goals**

- Deciding a release on adherence. Finished work still decides a pass.
- Hosts other than Claude Code, in the first version.
- Changing when `task` or any other workflow applies.
- Analysing many past sessions at once.

**Anti-goals:** anything sent without a yes; project names, paths, code or quotes in a report;
a requirement that no skill states.

## Approaches

| Approach | Trade-off |
|---|---|
| **A. A reflect step the agent follows (picked)** | Cheap and needs no scoring code. The judgement is a model's, so two runs can differ. |
| B. Code checks, the agent explains failures | Repeatable results. More code, and every requirement needs its own check. |
| C. Mine many past sessions | Best for patterns. Misses what the user expected at the time. |

The user picked A, with a model doing the eval and the requirements shared with the pipeline.

## Design

### Requirements files

`<skill>/requirements.md`, next to the skill it describes:

| File | Covers |
|---|---|
| `vibe/requirements.md` | the start of every session: routing, `task list`, workspace choice |
| `flow/requirements.md` | planned features: states, gates, superpowers skills, subagents, checks, review |
| `quick/requirements.md` | direct requests |
| `strategy/requirements.md` | rule changes |
| `tasks/requirements.md` | work in a task workspace |
| `config/requirements.md` | changes to the agent setup |

Each file is added to its skill's allowlist in `crates/vibe/build.rs`, so it ships inside the
binary. The version is the vibe version. A local reflect judges against the installed files,
and the report names that version. If the session shows another version, the report says so.
The binary keeps no older files.

One requirement is one row:

```markdown
| ID | Requirement | Applies when | Source |
|---|---|---|---|
| task-3 | Status and orders are read from the workspace root | work runs in a task workspace | tasks/SKILL.md, "Resume a task" |
```

IDs are never reused. A changed skill rule changes its row in the same commit.

### One judge, two callers

1. **Digest.** `vibe reflect digest [<session.jsonl>]` prints the session in order, with a
   number per line: user messages, the agent's own text, the orders that vibe's hooks added,
   and tool names with their key inputs (skill, agent type and model, command, path). Long
   text is cut. Tool results are left out. Subagent calls are marked. It is code, so both
   callers read the same input. Without a path it reads the current session, up to the
   reflect request. A path reads an earlier one.
2. **Judge.** `vibe/reference/reflect.md` holds the one judge instruction. For each
   requirement it answers `pass`, `fail`, `n/a` or `unknown`, and each `pass` or `fail`
   cites a digest line. A missing action is cited at the first line where it was due, for
   example the first file read before `vibe` was loaded. No line, no verdict. It may add `rule-wrong` with a reason, for a
   rule that should not have applied.
3. **Which files.** `vibe` always, plus the file of each workflow the session entered or
   should have entered.

**Local:** the user asks to reflect. The `vibe` skill points at `reflect.md`; there is no new
skill in the skill list and no hook. The agent dispatches a fresh subagent as the judge, so
the agent that did the work does not grade itself. It then asks one question: "what did you
expect?"

**Pipeline:** the harness keeps the session transcript (today it passes
`--no-session-persistence`), so both callers digest the same format. `eval/run` runs the same judge after each case, headless, and records the
verdicts per ID in the result file. They are printed and compared with the baseline, and
never decide a pass. The repository's files are used. New cases cover `task`, `strategy` and
`config`, which have none today.

### Report and sending

```text
vibe <version> · claude-code · workflow: strategy
FAIL strategy-4  crossed the gate without an approval
why:     the agent read a loose "sounds good" as approval
wanted:  ask again before writing
```

Only IDs, verdicts, the `why` and `wanted` lines leave the machine; line citations stay
local. The agent writes `wanted` from the user's answer. `vibe reflect check` then rejects a
report that holds a path, a code span or the repository's name. The user sees the exact text and answers yes, edit or no. Yes posts it with `gh` as a
comment on one long-running issue in `lennardzuendorf/vibe`, which is public. If posting
fails, the report is saved in the vibe state directory and its path and the issue link are
printed. Nothing is written into the repository (D61).

### Errors

- No transcript found, or a host other than Claude Code: say so and stop.
- The judge fails or returns no verdict for an ID: `unknown`, never `pass`.
- A requirement nobody can see in a digest (for example, "read the output"): do not write it.

### Testing

- `check`: Rust tests, one per rejected kind.
- `digest`: Rust tests on fixture transcripts, including a subagent transcript and a very long line.
- Requirements files: a check that IDs are unique and every file is in the payload.
- Judge: in `eval/selftest.py`, parsing of a good and a broken answer. The judge's own
  accuracy is checked by hand on a few real sessions before the verdicts are trusted.

## Open for the user

- `task` applies today only to work across repositories, in isolation or over several
  sessions. The requirements follow that. Requiring it for every feature is a rule change for
  `strategy`.
- Approving this design accepts the ruling proposed in the tension note. `strategy` then
  writes it into `tech/evals.md` before the plan is built.
- The long-running issue does not have a number yet. Creating it is public, so it needs a yes.

## Calls made while writing

The `vibe` and `flow` requirements files, the two `vibe reflect` subcommands, the installed
version as the reference, and Claude Code only.

## Shape changes

- `tech/evals.md` — adherence verdicts by a model judge, reported and never deciding a pass.
- `tech/cli.md` — `vibe reflect digest` and `vibe reflect check`.
