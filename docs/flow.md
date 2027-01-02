# Flow reference

How to configure what the flow injects, how the write policy works, and where runtime state lives.
[Strategy](strategy.md), [Task](task.md) and [Quick / Debug](quick-debug.md) use Flow to track
state and enforce gates. Vibe routes requests and coordinates cursor decisions. Flow provides the
machine, gates, policy, evidence and hooks. The bare Flow skill helps inspect and recover state,
then points to the active owner. See the [flow guide](../flow/README.md) for the machine itself.

```mermaid
flowchart LR
    request[Request or active cursor] --> router[Vibe: route and coordinate]
    router --> owner[Workflow owner: procedure and orders]
    owner --> router
    router --> flow[Flow: state, gates and evidence]
    flow --> router
```

## States

The machine uses `idle` and twelve workflow states. Returning to `idle` is always legal. Consult the current owner before abandoning work.

| state | next | gate |
|---|---|---|
| `idle` | setup.detect, strategy.brainstorm, feature.design, quick.triage | — |
| `setup.detect` | setup.apply, idle | — |
| `setup.apply` | idle | — |
| `strategy.brainstorm` | strategy.spec, idle | **human approves direction** |
| `strategy.spec` | strategy.brainstorm, idle | — |
| `feature.design` | feature.plan, idle | — |
| `feature.plan` | feature.impl, feature.design, idle | **human approves plan** |
| `feature.impl` | feature.verify, idle | — |
| `feature.verify` | feature.compound, feature.impl, feature.plan, idle | **human approves ship** |
| `feature.compound` | idle | — |
| `quick.triage` | quick.fix, feature.design, idle | — |
| `quick.fix` | quick.verify, idle | — |
| `quick.verify` | quick.fix, idle | — |

## Injection config (`vibe.json`)

The per-turn orders come from the skill that owns each state. Strategy and Quick hold their orders. Task owns all `feature.*` orders and Config owns
`setup.*` orders. Everything else vibe injects — the
per-turn style rule, session-start rules, and the standing rules rendered into
`AGENTS.md` — is **content**: blocks authored once, composed into channels,
configured as data. Shipped defaults live in
[`content/vibe.default.json`](../flow/content/vibe.default.json) +
[`content/blocks/**`](../flow/content/blocks); a project overrides any of it from a root
`vibe.json` that install never rewrites.

Every channel declares a **trigger** — the cadence that decides whether it is
injected on *this* turn. Three classes, and a channel that declares none is
`level` (nothing silently stops being injected because a field was misspelled):

| Trigger | Fires | Why |
|---|---|---|
| `level` | **every turn** | standing facts. This is the only payload that pays prompt-cache rent on every turn, so it stays tiny and byte-stable |
| `edge` | only on the turn **after the flow cursor moves** | the expensive payload — the full orders. The cursor key of the last inject is recorded in `.vibe/run/last-inject`; a missing or unreadable marker means "everything is an edge", so a first inject after install still carries the orders |
| `event` | only on a turn where **something happened** | a drift nudge or queued warnings. Worth saying when it occurred, worth nothing when it did not |

| Channel | Trigger | Form | Default blocks |
|---|---|---|---|
| `user-prompt.level` | `level` | summary, ≤2 lines | `flow.level` — `state=<state> · transition: <command>` |
| `user-prompt.edge` | `edge` | summary, ≤15 lines | `flow.edge` — `{{orders}}`, delegates, matching lessons; `flow.conduct` — how to accept a delegate's work, on states that dispatch one |
| `user-prompt.event` | `event` | summary, ≤10 lines | — (empty by default) |
| `user-prompt` | `level` | summary, ≤6 lines | `style.ste100` — brief technical English (ASD-STE100) |
| `session-start` | `level` | summary, ≤15 lines | — (no live state: this output replays stale after `--resume`) |
| `agents-md` | — | prose body, ≤80 lines | `flow.invariants` (write policy, rendered from `content/policy.json`), `delegation.subagents` (model tiers), `delegation.workflows` (dynamic workflows) |

The flow composes `user-prompt.level` and `user-prompt.edge` itself; a project
configures the other channels.

```bash
vibe flow render agents-md --check  # exit 1 when the AGENTS.md write invariants are missing or drifted
vibe flow render agents-md --write  # sync its write invariants
vibe flow render active-rules --write  # sync the pinned lessons
```

```jsonc
// vibe.json — project layer, merged over the shipped defaults
{
  "channels": {
    "user-prompt": { "remove": ["style.ste100"], "add": ["team.review"] },
    "session-start": { "add": ["team.review"] },
    "team.oncall": { "trigger": "event", "budget": 4, "blocks": ["team.pager"] }
  },
  "blocks": {
    "team.review": {
      "title": "Review rules",
      "summary": "review: name the failing case before proposing a fix"
    }
  },
  "placeholders": { "team": "platform" }
}
```

Text may interpolate `{{state}}`, `{{flow}}`, `{{phase}}`, `{{feature}}`, `{{next}}`,
`{{transition}}` (the commands that cross those edges) and any name under
`placeholders`. An unknown placeholder stays literal.

Degrade: a malformed `vibe.json` means less injected text — never a failed hook. Edge detection fails **open**: an absent, unreadable,
empty or corrupt `.vibe/run/last-inject` reads as "the cursor moved", so the worst
case is one extra turn of the full orders. `vibe install --local` gitignores `.vibe/run/`,
which holds the cursor, the receipts, the warnings log and that marker.

On a host without hooks `AGENTS.md` is the only carrier. So
[the instructions template](../flow/reference/templates/AGENTS.md) ships the rules block
already rendered; tests hold it against the policy and the blocks it comes from.

## Write invariants (`content/policy.json`)

The write policy is **data**, not code and not prose:
[`content/policy.json`](../flow/content/policy.json) holds one rule per guarded path;
each rule's arms say allow, warn or block per state. Both halves of the harness read that one
file: `vibe flow policy decide` (the same call the `PreToolUse` guard makes) and the
`{{invariants}}` placeholder that renders the rules as prose into `AGENTS.md`.
Neither restates the other, so the shipped text cannot drift from the enforcer.

```jsonc
{
  "id": "lessons",
  "match": "docs/spec/lessons.md",              // a literal path or a glob; an array is allowed
  "arms": [                                  // read top to bottom, first match wins
    { "states": ["feature.compound", "setup.apply", "strategy.spec", "quick.verify"],
      "verdict": "allow", "reason": "" },
    { "states": "*",                         // "*" is the else arm
      "verdict": "block", "reason": "…lessons are written at flow end… (current: {state})" }
  ]
}
```

Ask the policy anything, without a hook in the loop:

```bash
vibe flow policy decide docs/spec/lessons.md          # verdict for the CURRENT cursor
vibe flow policy decide docs/spec/product.md feature.impl  # …or for a named state
vibe flow policy list                             # the loaded rules, one per line
vibe flow policy render                           # the {{invariants}} prose
```

`policy decide` prints `allow` / `warn:<reason>` / `block:<reason>` and exits 0
for **every answered verdict** — the verdict is never the exit code; translating
it is the caller's job. It exits **2** only when the policy could not be loaded
as a usable rule set (malformed file, unknown version, zero rules), because a
policy that degraded to "no rules" would answer `allow` for every path on earth.
The guard treats that refusal as a block, so a broken `policy.json` never opens it.

The shipped rules, in one sentence each:

1. **`.vibe/run/flow/state.json`** and its older locations — blocked in every state; the cursor is
   written only through the writer (`vibe flow state set`).
2. **Lessons under `docs/spec/` and the legacy dot-spec root** — blocked outside the
   flow-end states that carry the conditional lesson step.
3. **Root specs under `docs/spec/` and the legacy dot-spec root** — blocked outside the
   states that own the root specs. `product.md` also warns in `quick.fix`, so that a direct request
   which states the new behaviour may update that requirement. `contexts/` warns outside
   `strategy.spec` and `setup.apply`.
4. **Decisions under `docs/spec/decisions/`** and the legacy dot-spec root — a warning
   outside `strategy.spec` and `setup.apply`.
5. **Feature specs under `docs/spec/` and the legacy dot-spec root**, plus
   **`docs/superpowers/specs/*`**, **`CLAUDE.md` / `AGENTS.md`**, and
   **`src/*` + `tests/*`** — warn-only bands.
6. **`.planning/*`** — GSD's read-only state store; writes block except at idle.

The *authoritative* state lists are in the file, and `policy render` prints them;
this page deliberately does not copy them.

**What the guard reaches:**

1. **File tools only, plus a Bash warn.** The hard blocks intercept
   `Edit` / `Write` / `MultiEdit` / `NotebookEdit`. A raw shell write (`echo >> docs/spec/lessons.md`,
   `sed -i`, `tee`, `mv`/`cp`/`rm`) does **not** hit that path, so the guard also
   runs a warn-only Bash **sniffer**: it text-scans the command for a write-shaped
   op aimed at a guarded path and nudges. It never blocks (false positives are
   certain), a pure read like `grep docs/spec/lessons.md` never warns, and a
   `state set` command is never warned about `state.json`.
2. **The writer is the gate.** `state set` refuses an unknown target, a target
   outside `next`, and a gated edge without `--confirm`, and appends one ledger
   line per accepted write.

## Simplify, review and wrap-up

The order in a feature or a quick fix is: tests pass, simplify, tests again, review.

### Moves that need a receipt

| Move | What it needs |
|---|---|
| `feature.impl` → `feature.verify`, `quick.fix` → `quick.verify` | a simplify pass over the current files |
| `feature.verify` → `feature.compound` | `--confirm`, a feature name and a current review receipt |

`state set idle` needs nothing. Leaving `feature.verify` backwards (to `impl` or `plan`) needs nothing either.

### `vibe flow simplify`

`vibe flow simplify` lists the files the branch changes (committed or not, plus untracked ones) and prints a
short checklist. After a pass it lists only what changed since. `vibe flow simplify done --check "<command>"`
runs the command in the project root and, when it passes and leaves the tree as it was, records the pass.
Any later change to the tree ends it.

- A change of only documents and lock files needs no pass: everything under `docs/`, `*.md` and `*.rst`,
  and the usual lock files. A `*.txt` file outside `docs/` counts as code.
- A `.md` file that an agent runs or reads counts as code: `SKILL.md`, and any other but `README.md` in a
  folder named `agents` or `commands` (not under `docs/`) or in or below a folder that holds a `SKILL.md`
  (a root `SKILL.md` covers neither the root's own files nor `docs/`).
- The receipt covers the project's own tree. With the change in worktrees, pass `--worktree <path>` for each.
- The receipt shows that a pass was declared and the check passed on those files. It cannot show that the agent
  looked hard.
- Without Git the requirement warns and passes.
- On a local `main` or `master` without an `origin` counterpart, or with no base branch at all, committed
  changes cannot be seen. The move then warns and passes, unless a pass saw this very tree. Check them with
  `vibe flow simplify --base <ref>`.

### `vibe flow compound`

Run it in `feature.compound` or `quick.verify`, with `--lesson <file|->` or `--no-lesson "<reason>"`. A lesson
is one `### ` block with `**Rule:**` and `**Tags:**` lines. `--dry-run` prints the plan and changes nothing.

For a feature, it first checks, and a refusal changes nothing:

- every plan step is ticked (or `--open-steps "<reason>"`);
- each file named in the design's `## Shape changes` section differs from the branch base;
- no `questions/tension-*.md` is open;
- the spec root changed, the design declares `none`, or you pass `--no-facts "<reason>"`; and `vibe spec validate --strict` passes.

Before you run it, write the shape changes that the design declared; a rule change needs the strategy track
([D56](spec/decisions/d56-the-spec-is-context.md)). The command writes no spec facts, it only checks them.
Then it adds the lesson to `lessons.md`, renders the active rules into `AGENTS.md` and validates.
Last it removes the design and plan and returns to `idle`. After an interruption, run it again.
A project whose spec lives in the global
store is wrapped up with `vibe-spec` instead.

In quick work it needs a current review receipt, records the lesson (in the receipt when there is no spec root),
renders the rules and returns to `idle`. If it stops after writing, finish with `vibe flow state set idle`.

The command never commits, pushes, merges or opens a pull request. Leaving `feature.compound` with
`state set idle` shows as `unfinished` in `vibe flow status`; the line says that nothing is open if you wrapped
up by hand.

## Who does the work

In `quick`, the main agent conducts: it holds the request and the verdicts, dispatches and accepts. The
`builder` agent builds test-first, for `quick` and for `task`. The `debugger` agent finds a cause that
reading cannot show. The main agent edits by itself only a docs-only change or one obvious line. On a host
without subagents it says so and does the step inline. The `AGENTS.md` template names no model: it names
the roles light, worker and strong, and your repository's instructions choose the model.

## Debug sessions and probes

The `debug` skill works inside `quick.triage`, or from `quick.fix` when a fix does not hold. It changes
nothing for good. It hands the proven cause to `quick`, which fixes it. The verbs are in the
[CLI reference](cli.md#debug--vibe-debug).

The session lives in `.vibe/run/debug/` where the repository has adopted vibe and Git ignores that path,
else in vibe's state directory. A probe sits between a `vibe-debug:begin <id> <probe>` and a
`vibe-debug:end <id> <probe>` comment line. It only adds lines, so removing the block restores the file.

| Move | While a probe is found |
|---|---|
| `vibe flow simplify done`, `vibe flow compound`, `vibe debug end` | refused |
| `state set quick.verify`, `state set feature.verify` | refused |
| `state set idle` | warns and goes on |

A proof run (`vibe debug run --as proof`) repeats the failing command in the directory where the failing
batch ran, wherever you start the proof. If that directory is gone, the proof stops with an error. It needs
3 clean runs if every one of at least 3 runs failed before, else `max(20, 3 / fail rate)`; only the runs of
the same command in the same directory count. It runs that many times, also above the limit of `--repeat`.
Each run has the `--timeout` of the failing batch, unless you give one. If the failure was recorded only
with `--manual failed`, there is no command to repeat: the proof prints `by hand:` and exits 1. Then the
user repeats the steps, and you record `vibe debug run --manual clean`.

A batch from an older session file has no directory. Its proof runs where you start it, and its runs are
not counted with those of a batch that has one.

Limits of the probe guard. A clean result does not prove that nothing is left, so read the diff too.

- It searches with `git grep -I`, which skips files that Git treats as binary, also by a `-diff`
  attribute. It does not search ignored files. It does read each file that was named to `vibe debug probe`.
- It does not search untracked files inside submodules or nested repositories.
- `vibe debug clean --check` lists changed files of the top checkout only: not of repositories inside it, and no
  ignored files.
- A probe without marker lines is not found. Without Git only the probed files are searched.
- A program that you run by hand writes events only with `VIBE_DEBUG_EVENTS=<session dir>/events.ndjson`.
- An attempt recorded with `--manual` is always a `fails` batch.
- On Unix a timeout, or an interrupted `vibe debug run`, kills the command's process group. A server that
  outlives a normal exit keeps running: stop it by hand.

## Projects from before the cursor moved

Rust `state set` writes `.vibe/run/flow/state.json`. Every reader
prefers that cursor once present. An older project keeps its
existing `.agents/skills/vibe/state.json` until the first `state set` moves it.
Migration leaves the legacy file untouched. Cursor writers refuse symlinks
whose physical target leaves the project.

Stop prefers `.vibe/run/flow/evidence/feature-<feature>.md` or `quick.md`.
It uses the corresponding legacy receipt only when the new receipt is absent.
A present stale or invalid new receipt cannot fall back to an older location.
Legacy-only projects retain legacy missing-receipt diagnostics.

Stop also blocks when Git tracks anything under `.vibe/run/flow`, or the receipt itself, because it
may have come with the change.

In a Git repository the receipt must come from a review ([review](../review/README.md)): it names a run
(`run:`), that run's verdict is `passed`, the code is still what the run saw, and the receipt belongs to
the current cycle. Where no host can review, a receipt with `verdict: passed` and `independent: false`
in its frontmatter passes instead. Without Git, or where no review can snapshot the tree (a submodule,
a root below the Git top), the existence and cycle rules apply alone.

The gate waits while Claude Code reports a running subagent. In a Git worktree with a cursor of its own,
the hooks use that cursor. In a repository on the embedded flow data, an `idle` cursor applies no state
rule, like no cursor; the cursor file itself stays protected.
