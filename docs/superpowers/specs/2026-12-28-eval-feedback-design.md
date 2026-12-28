# Eval and feedback: one set of checks, used in your sessions and in evals

Status: draft, waits for your approval.

**In short:** each workflow gets a short file of checks that ships with vibe. When work ends, `vibe reflect` reads the session and reports which checks passed. Evals use the same checks, on demand and at a release.

## Context

**Serves:** `docs/spec/plan.md`, M1 "Measure first", and `docs/spec/questions/adherence-follow-ups.md`.

**Constrained-by:**

- D63: finished work decides an eval pass, never which skill was loaded. A skill change needs a recorded baseline. Data loss fails a release.
- D61: a guest repository gets no trace of vibe.
- D58: a hook starts no process and makes no network call.
- D28: no gate reads the ledger. D19, D54: no new dependency or crate edge.
- `tech/evals.md`: no real home folder, no model judges in 1.0. `tech/ci.md`: one pull request workflow.

**Open conflict:** `docs/spec/questions/tension-reflect-model-judge.md`. It blocks only model answers inside evals.

## Approaches

| Approach | For | Against |
|---|---|---|
| **A. Share the checks (you picked this)** | Users need only `vibe` | We maintain a transcript reader |
| B. promptfoo | Ready-made runner and judges | Needs Node, and does not help in a user's session. Look again with OpenCode |
| C. Containers and a key forwarder | The agent never sees the key | Much to maintain for a few runs per release |

## Design

### 1. Checks

One `checks.md` beside each skill: `strategy`, `quick`, `tasks`, `config`, `flow`. A sixth, in `vibe`, holds the rows that all share. They ship in the binary. Agents do not load them in normal work.

Each row has an ID such as `vibe.first`, the check, when it applies, and who answers it: code or a model.

| File | First checks (code) | First questions (model) |
|---|---|---|
| `vibe` | loaded first; the workflow's skill is loaded too | right workflow? |
| `flow` | superpowers used to design, plan and build test-first; every subagent call names a model | each gate crossed on a literal approval? subagents given the right work? |
| `quick` | `quick.triage` set before the first edit | needless question asked? failing test seen first? |
| `task` | `vibe task list` ran before new work; edits stay in the workspace | workspace needed but missing? |
| `strategy` | brainstorming used; hubs read before the first spec write | direction approved literally? |
| `config` | `vibe config status` ran before a sync; no host file edited by hand | - |

- Outcomes are `pass`, `fail` and `unclear`. A row that does not apply is left out and counted.
- A skill change updates its checks in the same commit.

### 2. Reading a session

`vibe reflect` lives in `crates/vibe`. It reuses the skill detection in `crates/vibe-spec/src/transcript.rs`.

Claude Code sets `CLAUDE_CODE_SESSION_ID` for each command, also inside a subagent.

1. `vibe flow state set` adds that ID to its ledger line, as a new `session` field.
2. The prompt hook adds one ledger line when a new session works on active work.
3. A piece of work runs from the ledger line that leaves `idle` to the line that returns there. Its sessions are the IDs on those lines.
4. For each ID, reflect opens `<config>/projects/*/<id>.jsonl` and `<id>/subagents/agent-*.jsonl`. `<config>` is `CLAUDE_CONFIG_DIR` or `~/.claude`.

"Loaded first" looks at the whole session, the other checks at the time span of the work.

**When it cannot know, it says so.** Claude Code calls this format internal and may change it in any release. It deletes transcripts after 30 days by default. A missing file, another host or unreadable lines make the affected checks `unclear`, with the reason. `eval/probe` gets a free check that the reader understands the installed Claude Code.

### 3. Reflect in the compound loop

Today `vibe flow compound` checks, writes the lesson, removes the design and plan, and moves to `idle`. Reflect runs **after** that move:

1. Compound starts `vibe reflect` as a child process with a 15 second limit. The work is already saved, so a crash or hang gives one warning and compound still exits 0.
2. Reflect answers the code checks, saves the report, and prints the failures and the open questions with numbered excerpts.
3. The agent gives the questions to one small subagent, so that it does not grade itself. If it must answer itself, the report says so.
4. `vibe reflect answer <report> --file <answers>` stores the answers. An answer that cites no excerpt line, or is missing, is `unclear`.

vibe itself starts no headless agent for this: that would be an extra paid run per wrap-up.

**Work that never reaches compound:**

| Work | How it is reflected |
|---|---|
| `strategy`, docs-only `quick`, an aborted flow | `vibe flow state set idle` runs the same child process, after the move |
| `task` | with the flow inside the workspace |
| `config` | the skill's last step is `vibe reflect`, for the current session |
| vibe was never used | nothing triggers it. On request, `vibe reflect --recent 10` checks the last sessions of this repository |

The last row matters most for your question. A session-end hook could automate it later.

**The report** is in `<state>/reflect/`, readable by you only. `<state>` is `$VIBE_STATE` or `~/.local/state/vibe`. It holds versions, outcomes, line references and short reasons, but no copied session text. Nothing is sent.

### 4. Evals

`eval/run` stays the driver. Its scorers still decide a pass from the repository's state. After each run it calls the checkout's `vibe reflect --json` on the transcript and records the outcomes, replacing `used()`.

- Runs keep their transcript in the run's own home, so `--no-session-persistence` goes.
- One new case plans and builds a small feature. It needs superpowers, which evals do not install today.
- Questions stay `unclear` until the tension note is settled. Then one `claude -p` call without tools answers them.
- `compare` refuses another host version, as `tech/evals.md` already demands, or another setup.

**The workflow** is a new file, `eval.yml`, with two triggers: manual, and a `v*` tag. It is separate from `release.yml`, so it shares no token or secret with publishing, and has `contents: read` only. It **reports only** and cannot delay a release or turn it red. To keep D63, you run it by hand before you tag, and do not tag on data loss or another zero-tolerance failure.

**The key.** The agent under test can read it, because it runs commands in the same job. We accept that and limit the damage: an evals-only key with a spend limit, in a GitHub environment open to `main` and `v*` tags only. The job holds nothing else but a read-only GitHub token.

**What becomes public.** Logs and artifacts of this repository are public, and GitHub's masking misses an encoded key. So the job prints and uploads only scores, check outcomes, versions, cost and fixed error codes. Transcripts and raw error text are deleted with the runner. A person commits the result as a baseline.

**Local paid runs.** Without a token, `eval/harness.py` uses your real home. All five committed results ran that way. That fallback goes: no token, no run. Even with a token the agent runs as you and can read your files, so outside CI `eval/run` refuses without `--unsafe-local`.

**`eval/activation/run.sh`** puts your OpenCode provider keys next to an agent that may run any command. The folder is deleted; Git keeps its prompts.

## Phases

| # | Ships | Its check | Cost |
|---|---|---|---|
| 1 | Checks, transcript reader, `vibe reflect`, `--recent` | Rust tests on cleaned transcripts: a good and a bad one per check, a cut file, an unknown format, two sessions, subagents | Free |
| 2 | Session IDs in the ledger, reflect after compound and `idle`, saved report | Compound exits 0 and is `idle` when reflect is missing, crashes or hangs. A guest repository is unchanged | Free to build; its skill text needs an eval pass (D63) |
| 3 | `eval.yml`, stricter `eval/run`, the feature case, `eval/activation` removed | Without a key the job fails clearly. A planted fake key appears in no log or artifact | About $5 for 23 runs in the last record; new case not priced |
| 4, later | Anonymized summary to one vibe issue, after the user approves the exact bytes. Then OpenCode | Own design | - |

Phases 2 and 3 ship in one release.

## Decisions for you

1. **Should a bad eval block a release?** Recommended: no. The manual run before the tag is the real decision.
2. **Spend limit?** Recommended: $10 per run set and $30 a month on the key.
3. **Model answers in evals?** Recommended: yes, reported only. `strategy` must settle the tension note. Do it before this feature's own wrap-up: compound refuses while a note is open.
4. **Delete `eval/activation`?** Recommended: yes.

## Out of scope

Containers, promptfoo, other hosts, evals on pull requests or a schedule, sending reports, blocking anything because of a check, automatic fixes.

## Unverified

- Whether the runner can install superpowers at a pinned version, and whether the headless agent may start subagents with today's allowed tools.
- Where transcripts of subagents from a workflow script are stored.
- Whether the last lines are on disk when reflect runs. Claude Code writes them with a delay.

## Shape changes

- `tech/evals.md` — shared checks, when evals run, no real-home fallback.
- `tech/ci.md` — `eval.yml`, its key and public output.
- `tech/cli/cli-binary.md` — `vibe reflect` and its report.
- `parts/flow/flows/workflow-surface.md` — reflect after the move to `idle`, `session` in the ledger.
- `platform/file-layout.md` — `checks.md`, and what `eval/` holds.
