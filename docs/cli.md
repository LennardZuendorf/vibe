# CLI reference

The full command guide for Vibe Kit. For workflow examples, start with [Strategy](strategy.md),
[Task](task.md) or [Quick / Debug](quick-debug.md).

## Four concerns, one binary

`vibe` is the front door. Each concern has its own command, its own data and a narrow contract to the others, so you can adopt one without adopting all four. Independent review of a change is a separate command, `vibe review`: see the [review guide](../review/README.md).

### Memory — `vibe spec`

The spec is the project's durable brain: `product.md`, `tech.md`, `design.md`, `plan.md` and `lessons.md` under `docs/spec/`, with typed feature notes beside them. Agents read decisions instead of rediscovering them, and the validator keeps links, frontmatter and required sections honest.

```bash
vibe spec project init --mode repo-first   # specs live beside the code
vibe spec init                             # seed the four hubs and lessons
vibe spec validate --strict                # fail on structure, links or drift
vibe spec for src/billing/refund.rs        # the notes that cover a path
vibe spec tidy                             # what is stale; changes nothing
vibe spec mcp --stdio                      # serve the spec to any MCP client, every tool
vibe spec mcp --stdio --tools agent        # only the plan, lookup and lesson tools
```

`--mode global-first` keeps the same tree outside your checkouts and shares it across clones and worktrees. The spec is Markdown with frontmatter, so it reviews like code.

A lesson is a rule learned from a mistake. `lessons.md` holds the ones that apply everywhere, and `lessons/<topic>.md` holds the rest (at most 8 files). A repository that does not use vibe spec keeps its lessons in the vibe store, and nothing is written into it.

```bash
vibe memory for src/billing/refund.rs      # the lessons that apply to a path
vibe memory learn "<rule>" --applies src/billing/   # save one; --topic picks a file
vibe memory tidy                           # stale lessons; changes nothing
vibe memory move <id> <topic>              # move into a topic file
vibe memory merge <id> <into>              # fold one lesson into another
vibe memory retire <id>                    # remove a lesson
```

#### Spec quality commands

| Command | Behavior |
|---|---|
| `vibe spec format -- <path>` | Apply two fixed Markdown formatting rules to explicit local paths. Add `--dry-run` for preview, including on global-first. |
| `vibe spec validate --strict --pre-merge` | Run structure checks and drift against the whole spec and matching checkout. Findings or incomplete evidence give a nonzero result. `--json` returns the combined profile with separate results. |
| `vibe spec review --base <ref>` | Independently review a repo-first Git candidate, with a reviewer and verifier. See [Strategy review](strategy.md#align-approve-and-write). |
| `vibe spec fix -- <path>` | Apply a mechanically proven local link repair to one file. Use `--dry-run` to preview. |

`validate --pre-merge` rejects file filters, spec-only mode and hook output. Existing
`validate` and `check-drift` keep their established scopes, outputs and exit codes.
Validation and mechanical Fix run without a model. Format and Fix skip frontmatter outside
the supported scalar and list grammar, including nested mappings and aliases.

For Strategy, use `vibe spec review --strategy --base <ref> --approval-file <path>` to attach the
proposal shown, the affected rules and the user's exact approval. Use
`vibe spec review --strategy --base <ref> --request-file <path>` for the original wording-only request.
Supply these files from outside the checkout only when the operator or trusted workflow
can attest to the original words. To check a private review result without starting a
reviewer, use `vibe spec review --strategy --base <ref> --check-run <id> --json`. Run the check
from the same checkout-relative directory with the same spec root selection.
A Strategy receipt requires affirmative authorization. Spec Review reports exact unchanged
inherited plan and design artifacts separately and checks distinct staged and working snapshots.
The absolute `validate --strict --pre-merge` check still treats artifacts as errors.

Agent Fix has a distinct proposal and apply sequence:

```bash
vibe spec fix --agent --base <ref> --review <run-id> --proposal-out <private-path> -- <path>
vibe spec fix --apply-plan <private-path> --approve <id>
```

The first command requires a current, completed review and writes the proposal outside
the checkout. Use `vibe spec fix --agent --help` for proposal options. Inspect the displayed
patch before invoking the second. Application refuses
changed bytes, stale candidates, and edits outside the authorized file or change class.

### Flow — `vibe flow`

The flow is a 13-state machine. Every state names the skill it hands to, the delegates it may call, the files it may write and the states it may move to. Most edges advance automatically; `strategy.brainstorm → strategy.spec`, `feature.plan → feature.impl` and `feature.verify → feature.compound` are gated and need an explicit confirm token.

```bash
/flow feature.design my-feature   # in your agent: start and name a feature
vibe flow status                  # state, next, delegate, tier, artifact
vibe flow orders                  # what this state asks for, right now
vibe flow simplify                # the changed files and a simplify checklist
vibe flow simplify done --check "<test command>"   # run the check and record the pass
vibe flow compound --lesson lesson.md             # wrap up (or --no-lesson "<reason>")
vibe flow state set idle          # abort — always legal
```

Three moves need a receipt: entering `feature.verify` or `quick.verify` needs a simplify pass, and leaving `feature.verify` for `feature.compound` needs a current review. `vibe flow compound` then adds the lesson, renders the active rules, removes the design and plan and returns to `idle`; `--no-facts "<reason>"` closes a feature with nothing to record in the spec. See [simplify, review and wrap-up](flow.md#simplify-review-and-wrap-up).

Hooks fire at session start, on every prompt, on guarded tool calls and on stop. Every turn, two byte-stable lines name the state and its transition command; the full orders arrive on the turn after the cursor moves. If a compaction or a missed turn loses them, `vibe flow orders` recovers them. The write guard covers `(Edit/Write/MultiEdit/NotebookEdit/Bash)`; on `Bash` it warns, on file edits it can block.

### Debug — `vibe debug`

The `debug` skill and its `debugger` agent use these verbs to find a cause and prove it. There is one
session per checkout, and it stays on disk, so a new chat can resume it.

```bash
vibe debug start flaky-login                       # open the session (a-z, 0-9 and '-', at most 48)
vibe debug note                                    # print the notes and the counts
vibe debug note --result NOT_FOUND "not the cache" # add a line that counts
vibe debug probe --lang py --hypothesis H1 --file app.py   # print a marked block to paste
vibe debug run --repeat 20 -- pytest -q tests/test_login.py
vibe debug run --as contrast -- pytest -q tests/test_other.py
vibe debug run --as proof                          # rerun the failure, in its directory, after the fix
vibe debug run --manual failed                     # record one attempt that the user made
vibe debug report --brief                          # the batches and their counts
vibe debug clean --check                           # list the probes and the files changed since start
vibe debug clean                                   # remove every marked block
vibe debug end                                     # delete the session; refused while a probe remains
```

| Verb | Options |
|---|---|
| `start <slug>` | — |
| `note [<text>]` | `--result` `ROOT_CAUSE`, `NEEDS_USER`, `NOT_FOUND`, `BLOCKED`, `DIED`, `REFUSED` or `NOT_FIXED` |
| `probe` | `--lang sh\|py\|js\|other`, `--hypothesis <H>`, `--file <path>` (all required) |
| `run -- <cmd>` | `--as fails\|contrast\|proof` (default `fails`), `--repeat` 1 to 1000, `--timeout <seconds>` (default 120; a proof: that of the failing batch), `--manual failed\|clean` |
| `report` | `--brief` leaves out the events per hypothesis |
| `clean` | `--check` changes nothing and exits 1 while a probe remains |
| `end` | — |

A command runs without a shell. A timeout counts as a failure, and exit codes 125 to 127 count as a run
that did not happen. A proof prints `proven:` or `not proven:`. Without `--repeat` it runs as often as it
needs, also more than 1000 times. For a failure recorded only with `--manual failed` it prints `by hand:`
and exits 1. See [debug sessions and probes](flow.md#debug-sessions-and-probes) for the session, the
guard and its limits.

### Config — `vibe install` and `vibe config sync`

One user-level store at `~/.config/vibe` holds the root `AGENTS.md`, your MCP server definitions and your skills. `vibe install` projects them into each host in that host's native form — a plugin, a config block, a small hook shim — and `vibe config sync` re-projects after you edit the source. Imported MCP secrets become `${PLACEHOLDER}` references instead of being copied into the store.

```bash
vibe install                 # every detected host, global scope
vibe install --local         # this repository only
vibe config sync             # after editing the store
vibe config status           # drift, skips and conflicts, per host
```

`vibe install` also registers vibe's own MCP server, `vibe`, which lets an agent read and tick plan steps (`vibe spec mcp --stdio --tools agent`). It is not a store entry:

| Host | Registered in |
|---|---|
| Claude Code, Codex, Factory Droid, OMP | the vibe plugin |
| OpenCode | the hook plugin |
| Hermes | vibe's block in `config.yaml` |

A server you call `vibe` yourself wins on Codex, Droid, OpenCode and Hermes. To switch it off, see [the MCP server per host](spec/areas/installer-mcp.md).

Agents get the same model from the `vibe:config` skill: edit the store, then `vibe config sync`; a host's own config file is never the place to edit, because the next sync overwrites it and `status` then reports drift the user never caused.

### Status — `vibe status`

`vibe` alone, or `vibe status`, shows every task on this machine: flow state, plan progress and what
waits for you. In a terminal it is a screen that stays up to date (`?` lists the keys, `q` quits).
It reads and never writes.

```bash
vibe                  # the screen; the help when vibe knows no folder
vibe status --plain   # the same rows once, as a table; also what a pipe gets
```

vibe never scans the disk. It knows the registered projects, the folders where
a flow moved since you installed this version, the folder you are in, and the other worktrees of those repositories. It cannot know
whether an agent is running: an age is the time since the last change. From this version on, `vibe flow state set` notes the folder in `~/.local/state/vibe/seen`; `vibe uninstall` removes these notes. The root of an old task folder shows only after its next flow
move, or when you run vibe inside it.

### Reflect — `vibe reflect`

`vibe reflect` checks how a piece of work followed its workflow. It reads the Claude Code session
transcripts and writes a report of `pass`, `fail` and `unclear` results. It never blocks anything,
sends nothing and writes nothing in the repository.

```bash
vibe reflect                              # the latest work in the flow ledger, else this session
vibe reflect --current                    # all of the session this runs in
vibe reflect --transcript session.jsonl   # one transcript
vibe reflect --recent 5                   # the last 5 sessions of this repository, one report each
vibe reflect answer <report> --file answers.json   # store the answers to the open questions
```

`--json` prints the report as JSON. Some checks need judgment: the text output lists them as open
questions, with numbered excerpts of the session. Give them to one small subagent and store its
answers, a list of `{"id","outcome","excerpt","reason"}`. Add `--self` if the agent that did the
work answers. An answer that is missing or cites no listed excerpt stays `unclear`.

Reports are saved under `~/.local/state/vibe/reflect` (`VIBE_STATE` moves it), readable by you only.
A report holds outcomes, short reasons and line references, not the text of the session. The
excerpts are printed and not saved. The exit code is 0 whatever the results are.

## What ships

- `vibe install`, `vibe uninstall` and `vibe doctor` across six hosts, at global and repository scope where the host has both.
- `vibe spec` — project registration, spec seeding, strict validation, MCP stdio, drift checks and feature promotion.
- `vibe flow` — the cursor, the state machine, per-turn orders, write policy, hooks, simplify and wrap-up.
- `vibe debug` — a debug session, marked probes and counted runs, with a guard on the verify moves.
- `vibe review` — headless reviewers on your change, with every finding checked and one verdict.
- `vibe status` — one screen of the tasks vibe knows on this machine.
- `vibe reflect` — checks of how a piece of work followed its workflow, from the session transcripts.
- `vibe config` — one store for instructions, MCP servers and skills, projected into every host.

## Instruction delivery

The local installer projects the root `vibe` route into the managed `AGENTS.md` block.
Claude gets it through a marked `@AGENTS.md` block in `CLAUDE.md`. The root skill routes once at main-session
entry, and not for a plain question. The existing SessionStart and prompt hooks use
`flow/content` to deliver Flow context and orders. To continue work, Task reads `vibe flow status`, the ticks, the
`Approved` line and the pull request.

`vibe config` manages user configuration and projection. The existing projections and hooks
deliver it.

**House rules.** One page of at most 300 words reaches Claude Code, Codex and OpenCode in every
repository, with or without vibe in it. It lives in a marked region of `~/.config/vibe/AGENTS.md`. Write
your own rules in that file outside the markers; vibe never changes them. An upgrade updates the page at the
next session, and `vibe uninstall` removes it ([D58](spec/decisions/d58-present-everywhere.md)).

## Questions

**Do I have to adopt all four concerns?**
No. The concerns share a binary, not a requirement: `vibe spec`, `vibe flow` and `vibe install` each stand alone.

**Does this only work with Claude Code?**
No. Claude Code, Codex, Factory Droid, OpenCode, Hermes and OMP are wired directly. Any other agent that reads `AGENTS.md` gets the rules as prose, and the spec and flow CLIs work from any shell.

**Where does my data live?**
The shared store is `~/.config/vibe`, project memory is `docs/spec/` and runtime state is `.vibe/run/`. All local, with no account and no sync service.

**How do I get rid of it?**
`vibe uninstall` reverses exactly what `vibe install` recorded and leaves the store, `docs/spec/` and your agent's own configuration alone. Remove the store directory afterwards if you want that gone too.

## Install

### Homebrew

The main way. `vibe-kit` is published to the tap:

```bash
brew install LennardZuendorf/tap/vibe-kit
vibe install
```

The formula installs the `vibe` binary. `vibe install` is still the step that wires your agents.

### One line

```bash
curl -fsSL https://raw.githubusercontent.com/LennardZuendorf/vibe/main/install.sh | sh
vibe install
```

`install.sh` is a POSIX `sh` bootstrapper. It downloads the tarball for your platform, checks it against `SHA256SUMS`, and installs `vibe` into `~/.local/bin` (`--bin-dir` changes the target). It links `vibe-spec` and `vibe-flow` beside it as compatibility symlinks to the same binary, so older instructions keep working.

The bootstrapper installs the binary and nothing else: it never edits agent configuration and never runs what it downloaded. `vibe install` is the step that does the wiring.

### From source

A dev build of `main`, or of your own checkout:

```bash
cargo install --locked --force --git https://github.com/LennardZuendorf/vibe vibe

git clone https://github.com/LennardZuendorf/vibe
cd vibe
cargo install --locked --force --path crates/vibe
vibe --version           # confirms the install, with its revision
```

cargo puts `vibe` in `~/.cargo/bin`. If you also have a release installed, `which vibe` shows which one runs.

`vibe-spec --version` works once `vibe install` or the bootstrapper has linked it. `./install.sh --from-source` builds with cargo only when no release binary fits your platform.

### Release 0.9.0

In release 0.9.0 vibe's skills do not load in Claude Code, its plugin does not load in OpenCode 1.x, its review runs on Claude Code only, and it has no house rules page. Version 0.9.1 fixes all of this. If the newest release is still 0.9.0, build [from source](#from-source).

What `main` has beyond the newest release is under [Unreleased](../CHANGELOG.md#unreleased) in the changelog.

### Hosts and scope

`vibe install` takes host flags and a scope:

```bash
vibe install                          # every detected agent (CLI on PATH or config dir present), this machine's store
vibe install --claude --codex         # only these; a named host without its CLI is an error
vibe install --all                    # every host; a host without its CLI is a skip note
vibe install --local                  # this repository: project config, AGENTS.md block, CLAUDE.md import, flow cursor
vibe install --scope=repo             # the same as --local, resolved from the git root of cwd
vibe install --scope=user             # this machine's store (--scope=global is the same store)
vibe install --only=superpowers       # plan only this tooling-manifest item
vibe install --yes                    # accept the defaults, ask nothing
vibe install --claude-cloud           # Claude Code on the web: user scope, nothing written in the repository
vibe install --local --opencode       # scope and hosts combine
vibe install --global --dry-run       # print the plan, write nothing
```

Host flags: `--claude --codex --droid --opencode --hermes --omp`. With no flag, `vibe install`
selects every agent whose CLI is on `PATH` or whose config directory exists, and skips with a
note any of those without a CLI. `--all` selects all six hosts but is not "explicit" like the
named flags: a host without its CLI is a skip note, not an error. `--all` cannot be combined with host flags. `--local`
writes the agent's normal project config (absolute paths are fine; vibe is
single-user tooling) and never touches `docs/spec/` or an existing flow cursor.

Choose one scope per host: Droid refuses a project install of a plugin already installed at user scope, so run `vibe uninstall --droid` before `vibe install --droid --local` (or the reverse). Codex has no project scope: `vibe install --codex --local` installs the plugin at user scope and writes only the project config block, so `vibe uninstall --codex --local` removes the block and leaves the plugin; run `vibe uninstall --codex` to remove it.

Every hook is `"<absolute vibe path>" hook <event> --host <id>`; rerun `vibe install`
after moving the binary. `vibe doctor [hosts] [--local]` checks the wiring and names
known gaps (for example OpenCode cannot force a Stop continue); it compares the hook
binary's major.minor with the running `vibe`. A second `vibe` further down `PATH` whose
version differs is named too — both paths, both versions, and which one the hooks run —
because an upgrade to the shadowed copy changes nothing you run.

### What `vibe install` installs

One manifest declares every piece of tooling the shipped skills assume, and both
`vibe install` and `vibe doctor` read it — they cannot disagree about what is there.

| Item | How it arrives | Needed by | Required |
|---|---|---|---|
| `vibe-spec`, `vibe-flow` | links beside the binary, by `vibe install` | every agent | yes |
| `superpowers` | official Claude plugin marketplace, through the host's CLI | Claude, Codex, Droid, OMP | yes |
| `feature-dev` | same marketplace | Claude | yes |
| `bash`, `jq`, `git` | must already be on `PATH`; vibe reports the fix, never installs it | every agent | no |

The set is the union of the agents you wire, deduplicated: an agent that was not
detected contributes nothing, and the report says `not-needed — claude not detected`
rather than installing its tooling anyway. A required item that is still missing makes
the run exit non-zero and names itself — a half-install is never green. `vibe doctor`
lists every item in the same words, and `--json` carries the same rows.

`--only=<item>` narrows the manifest items this run plans (`--only=superpowers`), and
`--scope=repo|user|global` names the place. `user` and `global` are the same store in
this build — vibe keeps one user store — so `global` is accepted as the alias you may
have read in the docs.

`vibe install` also adds `feature-dev` and `superpowers` from Anthropic's `claude-plugins-official` marketplace — both on Claude, `superpowers` on Codex, Droid and OMP — because the flow delegates to them by name, and a fresh container has neither. Pick your own set with `--plugin <id>` (repeatable) or `--no-plugins`, or pin it in `store.json` as `{"plugins": {"install": ["superpowers"]}}`: the CLI wins over the store, which wins over the per-host default. `vibe doctor` names each expected plugin as installed or missing, and `vibe uninstall` removes only what it installed, never the marketplace itself. The host-by-host table, and why OpenCode and Hermes legitimately get none, are in [`docs/spec/tech/`](spec/tech/).

### Uninstall

`vibe uninstall` reverses only what was recorded, and refuses to claim a clean restore
from an empty record list:

```bash
vibe uninstall [hosts] [--global|--local [DIR]] [--dry-run]
```

The global store (`~/.config/vibe`) stays, without the house rules; the `vibe-spec` / `vibe-flow` links made
by `install.sh` are removed by hand if you want them gone.

### Repositories from before 0.4

`vibe install --local` on a
repo with a legacy `.vibe/install-manifest.json` removes the wiring that manifest
owns (the `.claude/hooks/*` scripts, their `settings.json` entries and the copied
`.agents/skills/*`) and installs the new way. The flow cursor and `docs/spec/` are
never touched. The old `./install.sh <repo> [--only|--platform|--uninstall]` flags are gone.
Flow data left in the repo (`.agents/skills/vibe` or `.agents/flow`) overrides the data embedded in the binary, so a stale copy keeps old policy: `vibe doctor --local` warns about it; delete the directory to use the binary's data.

### Requirements

macOS or Linux, x86_64 or aarch64; Windows is not supported. `git` is needed for repository-scoped work. Building from source needs Rust 1.88.

## Development

```bash
cargo build -p vibe     # the single binary
task check              # what a pull request runs for your changes
task check -- --all     # everything
```

Without [Task](https://taskfile.dev), run `bash scripts/check.sh <name>`. The names follow the CI jobs:

| Name | Runs |
|---|---|
| `spec` | `vibe-spec validate --strict` and `check-drift`, built from this source |
| `lint` | `rustfmt`, `clippy`, `cargo-deny`, `shellcheck`, `actionlint` |
| `test` | `cargo test --workspace`, the installer and release script suites, the eval self-test |
| `docs` | the tests that read the README files and `docs/`; CI's `test` job runs it when only prose changed |
| `e2e` | `eval/probe`: the built binary and a real Claude Code against a local stub |
| `audit` | advisories against the locked dependencies (weekly in CI) |

`scripts/changes.sh` picks the jobs from the changed files. The rules name what may be skipped, so a file
no rule matches runs everything. macOS runs the tests again only when changed code talks to the operating
system or the build changes. The tests of the OpenCode and OMP shims need Node.
