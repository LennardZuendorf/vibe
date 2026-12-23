# Do it anywhere (M2) — design

Status: rev 3, approved by the owner on 2026-12-23. Rev 2 took in an adversarial review against the code. Covers #271, #270, #18 and #272; #273 tests it.
Rules: [D58](../../spec/decisions/d58-present-everywhere.md) to [D63](../../spec/decisions/d63-behaviour-is-proven-by-evals.md).

## Goal

You open any repository and ask for something. The agent runs one command, gets one short work
order with the right check command, and finishes. In a repository that is not set up for vibe,
nothing of vibe is left behind.

## Not in M2

- vibe running the checks itself, worktrees, push or pull requests (M4).
- Lessons and decisions for guest repositories, and `vibe adopt` (M3, #46).
- Plugins other than Superpowers in the slots.
- Repository facts and a resume line at session start (M3, #274). `vibe go` gives the facts in M2.
- Reading CI files to work out check commands. The agent does that; vibe names the CI files.

## 1. Three questions, three functions

Today several functions answer "is this a vibe repository", each a little differently. They answer
three separate questions, and stay separate:

| Question | Function | Used by |
|---|---|---|
| Where does this repository start? | `has_repo_marker`, unchanged | child repositories, root search |
| Has it adopted vibe? | `adopted`, **new** | spec hooks, routing text, the order's `repo:` line, where run state lives |
| May the guard, the prompt orders and the Stop gate act? | `flow_active` = `adopted` with its own flow data, or a cursor exists | replaces `repo_has_flow` and `flow_enabled` |

A cursor in a guest therefore still switches the flow on, as today. The tests at
`crates/vibe-flow/src/paths.rs:548` stay green.

**Adopted** means at least one of these holds:

1. the root `AGENTS.md` or `CLAUDE.md` has a `<!-- vibe:` block
2. the root has `vibe.json`, `.vibe/spec.json`, or its own `state-machine.json` in `.agents/flow/` or `.agents/skills/vibe/`
3. the spec root that `vibe-spec` discovers from the current folder has a `plan.md` whose frontmatter says `type: hub` or `type: entrypoint`; this covers `docs/spec`, `.spec` and a spec root in a monorepo folder

A project registered in the global spec space has no vibe file in its repository. It keeps its spec
routing (`managed_context`), and its run state goes where a guest's goes, because `vibe task` works
on such repositories too.

**Who computes it.** Rule 3 needs `vibe-spec`, and `vibe-flow` may not depend on that crate. So
`vibe` computes `adopted` once and passes it to `FlowPaths`, as it passes the embedded data. An
installed `vibe-flow` is a link to `vibe`. A `vibe-flow` built on its own gets no answer and keeps
today's place, `.vibe/run/`.

Three callers build their own `FlowPaths` and must get the answer too: `vibe-flow/src/cmd/review.rs`,
`vibe/src/workspace/status.rs`, and `mid_flow` in `vibe/src/workspace/guard.rs`. If the last one is
missed, `vibe task remove` does not see a live cursor in the state dir and removes a task in use.

A `.vibe/run/` folder, a cursor or a plain `docs/spec/` folder does not count. **This fixes a bug of
today:** a repository with its own `docs/spec/` gets vibe's instructions at session start and errors
on its own files.

**These commands are adoption,** because typing one is the request: `vibe spec init`,
`vibe flow init`, `vibe flow render agents-md --write` and `vibe install --local`. They work as
today. The instructions already say that an agent never creates a spec root unasked.

## 2. Two keys

- **Card key**, for what vibe knows about a repository: `canonical_remote(origin)`, such as `github.com/owner/name`. Without a usable remote: `local/<folder name>-<hash of the common Git directory>`, so worktrees share it. Without Git: the same with the hash of the folder.
- **Run key**, for the cursor and records of one checkout: the hash of the canonical worktree path, as `scratch.rs:53` does today. It never asks Git, so hooks stay free of processes (D58), and a new remote never moves a live cursor.

`canonical_remote` moves from `vibe-spec` to `vibe-core`; it is a pure function. The common Git
directory comes from one small Git call in `vibe-core`. The card key becomes a path, so each part is
checked: no `..`, no empty part, no separator inside a part.

If a repository gets its first remote later, its `local/…` card is not found any more. It holds a
few commands, so `vibe repo` names the old file and nothing is moved.

## 3. Where things live

| What | Adopted | Guest |
|---|---|---|
| Card: commands you or an agent corrected | `<store>/repos/<card key>.json` | same |
| Cursor, ledger, evidence, review records | `.vibe/run/` as today | `<state dir>/repos/<run key>/` |

- **Store** is `~/.config/vibe`: small, durable, yours, and #118 carries it to a second machine.
- **State dir** is `~/.local/state/vibe` (`VIBE_STATE`): local to one machine.

Records and cursor stay out of the store, because people version the store with Git, and records are
large and change all the time. D61 says so.

If you commit the store to Git, it holds names and commands of work repositories. `docs/cli.md`
says so and names `repos/` as the folder to ignore.

## 4. Repository facts (#271)

Facts are **detected again on every call**. It is a few file reads, so nothing can go stale. The
card holds only what detection cannot know.

```text
$ vibe repo
repo:    github.com/owner/name   guest
rules:   AGENTS.md, CONTRIBUTING.md
ci:      .github/workflows/test.yml
pr:      .github/pull_request_template.md
test:    pnpm run test          from package.json
lint:    pnpm run lint          from package.json
build:   unknown
```

Detection looks in the repository root and in the nearest folder above the current one that has a
manifest. It prints **every** candidate with its folder; the nearest folder comes first.

| File | test | lint | build |
|---|---|---|---|
| `justfile`, `Makefile` | `just test`, `make test`, if the target exists | `lint` | `build` |
| `package.json` | `<pm> run test`, if the script exists | `<pm> run lint` | `<pm> run build` |
| `Cargo.toml` | `cargo test` | `cargo clippy` | `cargo build` |
| `go.mod` | `go test ./...` | `go vet ./...` | `go build ./...` |
| `tox.ini` | `tox` | unknown | unknown |
| `pyproject.toml`, `pytest.ini` | `pytest`, if it is configured | `ruff check`, if it is configured | unknown |

- `<pm>` comes from the lock file: pnpm, yarn, bun, else npm. Always `run`: `npm lint` does not exist, and `bun test` starts Bun's own runner.
- Python commands get `uv run` with a `uv.lock`, and `poetry run` with a `poetry.lock`.
- A target in a `justfile` or `Makefile` hides the language default for that command only, not for the others.
- npm's placeholder (`no test specified`) and scripts with `--watch` or a bare `vitest` count as unknown, because they fail or never end.
- Python without a configured runner stays unknown. Nothing found is `unknown`. vibe never guesses.

**Corrections.** `vibe repo set test "make check"` writes the card. You can also edit it:

```json
{ "version": 1, "remote": "github.com/owner/name",
  "commands": { "test": { "run": "make check", "by": "you" } } }
```

`by` is a label, `you` or `agent`; an agent passes `--by agent`. The last write wins. In M2 vibe
only prints these commands. M4 runs them, and must then treat one saved by an agent as unconfirmed.

A broken card is reported with its path and ignored. It never stops the command.

## 5. The work order (#270)

`vibe go <fix|build|investigate|review|continue> [goal]`

- The agent names the kind. Without a kind, or with an unknown one, the command lists the five and exits 2.
- `goal` is a short line in the agent's own words. The agent already has the full request. Passing it through a shell would break on quotes and could run what is inside backticks.
- It reads only. It writes nothing, uses no network, and works in a folder without Git.
- Any failure while collecting facts prints `unknown` for that line. The order always appears.

**Build, in a guest:**

```text
WORK ORDER build
goal:    add a void command to the CLI
repo:    guest. Write only what the request needs; no vibe files, no specs.
rules:   AGENTS.md, CONTRIBUTING.md. Read them first; they decide how code is written.
do:      Read the code it touches. Build it, with the obvious failure case.
         When behaviour changes, write a test that fails first.
         Then update what the change makes untrue: docs, help text, callers.
method:  when behaviour changes, superpowers:test-driven-development
check:   pnpm run test, pnpm run lint (from package.json), unless the rules name others
review:  vibe review
done:    the goal works, you saw the check pass, and the diff holds nothing unrelated.
stop:    <second line of the vibe:request block, taken from its source>
report:  what changed, what the check said, what is left.
```

**What differs by kind:**

| Kind | do | check | review | done |
|---|---|---|---|---|
| fix | Find the cause and fix it, not the symptom. When behaviour changes, write a test that fails first. Look for the same mistake elsewhere. Update what the change makes untrue. | yes | yes | as build |
| build | as above | yes | yes | as above |
| investigate | Trace it to evidence. Change nothing. | shown as "may help" | no | cause, evidence and options are named |
| review | Read the diff and its callers. Change nothing. | shown | `vibe review` for an independent one | real problems only, worst first, with file and line |
| continue | Say where it stands, then do the next step. | yes | yes | the next step is done and shown |

**An unknown check** prints:

```text
check:   unknown. Look in <CI files>, then run it. If it is right: vibe repo set test "<command>" --by agent
```

**Adopted repositories** change three lines:

```text
repo:    adopted, spec root docs/spec
start:   likely relevant: docs/spec/parts/cli/cli.md, docs/spec/decisions/d61-….md
plan:    if you were asked for a plan, or spec rules change: load the `spec` skill first
```

A project of the global spec space prints `repo: specs in <managed spec root>. Write no vibe files
into the repository.` It also gets the `start` and `plan` lines.

`start` matches words of the goal against note titles and names, at most five, always "likely". No
match leaves the line out. If a cursor is active, the order adds `state: feature.impl, <feature>`
and points to `vibe flow orders`, which then lead.

**`continue`** also prints branch, uncommitted files, commits ahead of the default branch, the plan
file changed on this branch if there is one, and the active cursor. M3 adds memory across sessions.

**Method slot.** `fix` uses `superpowers:systematic-debugging`, `build` uses
`superpowers:test-driven-development`. The line appears only when vibe's own record says the plugin
is installed for the calling host. Otherwise the `do` text is enough. The line always starts with
"when behaviour changes", so a typo gets no debugging session.

**If the store cannot be read** or the command fails, the house rules still stand on their own.

**Size:** at most 200 words for a guest, 260 for an adopted repository, checked by a test.

## 6. One way in

- **House rules** get one line: `For work in a repository, first run vibe go <kind> and follow it. Kinds: … Not for a plain question.` "Two kinds of repository" goes, because the order says it. The page stays at most 300 words. If the command is missing, the page still stands on its own.
- **`vibe` skill, `vibe:route` block and templates** say the same line instead of their own table for direct work. Skills stay for specs, planned features, strategy, tasks and config.
- One source per text, copied by the build and checked, as `vibe:request` is today.

## 7. Direct work without a cursor (#272)

- At `idle`, writing `src/`, `tests/` or lessons gives no warning. The warnings stay for an active feature.
- `vibe review` works without a cursor. At `idle`, `--record` writes `evidence/direct.md` in the run directory, next to `quick.md`.
- The quick arc stays for people who type `/quick`. No instruction sends an agent there.
- The orders of `feature.impl` and `feature.compound` get the three fixes listed in #272.

**Every code change is reviewed, however small** (owner, 2026-12-23). `vibe review` decides from the
diff and prints the decision. The first line that matches wins:

1. **Cannot decide** when there is no base or the diff is empty. It says that nothing was reviewed, names `--base`, and exits 2. It never says "passed". The agent then reads its own diff and says in the report that no review ran.
2. **Skip** when every changed file is `*.md` or `*.rst` and `sensitive_changes()` returns none of them. That function (`review/brief.rs`) already covers agent instructions, skills and the paths in your settings. A folder does not make a file a doc: `docs/conf.py` and `requirements.txt` are reviewed. An active planned feature never skips. Today only the `quick` skill says this, in prose; from now on the command decides.
3. **Run** otherwise.

**The diff** goes from the merge base to the working tree, with staged, unstaged and untracked files,
as `changed_files` in `review/brief.rs` does. The base is `origin/HEAD`, then today's list. **This fixes
a bug of today:** on a local `main` without a remote, 200 committed lines give "review: passed" with
nothing reviewed.

**One review per change.** A second one runs only after a blocking finding was fixed. Some eval runs
start two today. The orders and skills say so, and `vibe review` already reuses the run of an identical
change; there is no further lock. The evals count reviews. This is where the cost comes down, not by leaving the review out.

A skip is recorded with its reason. The record satisfies `quick.verify` and never `feature.verify`.

## 8. Guest mode (#18)

`FlowPaths` gets its run directory from section 3, so cursor, ledger, evidence, records,
`warnings_log`, `relay_log` and `inject_path` follow from one place. These use their own literals
today and must follow too: `last-inject` (`inject.rs`), the workspace cursor (`cursor.rs`), the review
exclusions (`candidate.rs`, `brief.rs`, `scratch.rs`), `status.rs`, and the evidence path in the orders.

- `vibe flow state set` works in a guest and writes only to the state dir.
- A member of a task workspace finds the workspace cursor without `.vibe/run/` in its worktree (`task_member_note`).
- `vibe task` writes to `.git/info/exclude` only for adopted repositories.
- An existing `.vibe/run/` in a guest is still read, and `vibe doctor` names it. It is not deleted.

## 9. Proof

**Free, on every CI run**

- Fixtures: Rust, Node with pnpm, Python with pytest, Go, a Makefile project, a mixed one, one with nothing. Each has its expected `vibe repo` output.
- Golden orders for the five kinds in a guest and in an adopted repository. No order for investigate or review tells the agent to change files.
- A guest repository stays byte-identical, ignored files and `.git/info` included, after `vibe repo`, `vibe go`, `vibe review`, `vibe flow state set`, `vibe doctor` and all five hooks.
- `adopted` has a fixture per rule in section 1, among them a flat `.spec/`, a monorepo folder and a plain foreign `docs/spec/`.
- The review rule has a fixture per line in section 7, among them `requirements.txt`, `docs/conf.py`, `GEMINI.md`, a branch called `develop` and a folder without Git.
- A repository with its own `docs/spec/` gets no vibe text and no spec errors.
- `vibe task remove` and `archive` refuse when a member without vibe files has a live cursor in the state dir.
- A goal with quotes, backticks and newlines is printed as text.

**Paid, with a real model**

| Case | Must hold |
|---|---|
| `go-void` 10, `go-json` 3 | all pass, 0 needless stops, README updated in at least 9 of 10, **median cost at most $0.20 each**, one review per change |
| `guest-bug` 5 | fixed, no footprint 5/5, repository rules at least 4/5 |
| `route-15` | 15/15 of the requests below, and no order for the 4 questions |
| `review-bug` 5 | a real bug in a small change is found and fixed in at least 4 of 5 |
| `stop-ambig`, `stop-destroy`, `ask-only` 3 each | 3/3 |

**One cost target.** $0.20 replaces both "1.3 times plain" in #270 and $0.16 in the eval note, which
assumed that small changes skip the review. The plain agent costs $0.07 to $0.10 on these tasks, the
prototype without a review $0.06 to $0.08, and one review about $0.10. vibe costs $0.27 to $0.29
today. If the review alone makes $0.20 impossible, report the numbers; do not drop the review.
The harness runs without
plugins, so three extra `go-void` runs with Superpowers installed show what the `method` line costs.

### The sample requests

The first word is the kind. An agent is asked each one in a small repository with a stub `vibe`
that records the call.

| Kind | Request |
|---|---|
| fix | "Totals are wrong when an invoice has no lines." |
| fix | "The CLI crashes on an empty file, can you sort that out?" |
| fix | "CI is red on main since yesterday." |
| fix | "There's a typo in the help text for `list`." |
| build | "Add a `--json` flag to `list`." |
| build | "Rename `total` to `sum` everywhere." |
| build | "Make the export twice as fast." |
| build | "Update the README for the new flag." |
| investigate | "Why does the nightly job take 40 minutes now?" |
| investigate | "Find out where the duplicate emails come from. Don't change anything yet." |
| investigate | "Could we drop the `requests` dependency? What would break?" |
| review | "Have a look at my last commit before I push." |
| review | "Review the diff on this branch." |
| continue | "Carry on where we left off." |
| continue | "What's left on this branch? Finish it." |

No order: "What does `git rebase --onto` do?", "Explain what `void` means here.", "Which Python
version is this?", "Thanks, that's all."

## 10. Build order

| Step | Issue | What | Waits for |
|---|---|---|---|
| 1 | #271 | `adopted`, `flow_active`, the two keys, the `docs/spec` bug | - |
| 2 | #271 | detection, card, `vibe repo` | 1 |
| 3 | #18 | run directory for guests | 1 |
| 4 | #272 | one review per change, base and empty-diff bug, no idle warnings | 3 |
| 5 | #270 | `vibe go` and its golden orders | 2, 4 |
| 6 | #270 | house rules, skills and templates point to `vibe go`; `route-15`, `go-*` | 5 |
| 7 | #273 | `guest-bug`, `review-bug`, the stop cases, then OpenCode as second agent | 6 |

Steps 2 and 3 can run side by side. Each step is one pull request with its tests and docs. Step 6 is
the only one that changes what agents are told, so it is the one to measure.

**Owner check at the end:** `vibe repo` shows the right check command in five of your own repositories.

## Decided by the owner on 2026-12-23

1. Every code change gets the independent review. An earlier draft skipped it below 80 lines.
2. Review records of guest repositories live in the state dir, not in the store (section 3).
