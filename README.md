<div align="center">

<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/img/banner-still.png">
  <img src="docs/img/banner.gif" alt="Vibe Kit: vibe coding with structure." width="100%">
</picture>

### Vibe coding with structure.

[![release](https://img.shields.io/github/v/release/LennardZuendorf/vibe?style=flat&label=release&labelColor=0A0A0C&color=D4FF00)](CHANGELOG.md)
[![license](https://img.shields.io/badge/license-MIT-D4FF00?style=flat&labelColor=0A0A0C&color=D4FF00)](LICENSE)
[![built with](https://img.shields.io/badge/built%20with-rust-D4FF00?style=flat&labelColor=0A0A0C&color=D4FF00)](#install)

[Install](#install) · [Quickstart](#quickstart) · [Status](#see-every-task) · [What you get](#what-you-get) · [Agents](#agents) · [CLI reference](docs/cli.md)

</div>

---

Coding agents are good at doing work. They are poor at remembering it, at waiting for a decision, and at checking themselves.

Vibe Kit adds those three things to the agent you already use. Your project's decisions live in the repository, planned features stop for your approval, and a fresh agent reviews the result. It is one Rust binary that wires itself into Claude Code, Codex, OpenCode, Factory Droid, Hermes and OMP. There is no account and no service to run.

- **Memory that outlasts the session.** Requirements, architecture and lessons are Markdown in `docs/spec/`, checked by a validator and reviewed like code.
- **Gates you control.** The flow does not move from plan to code, or from review to done, without an explicit confirm. The agent is told to wait for yours.
- **Review by someone else.** Headless reviewers read the diff in a scratch copy. A second agent checks each finding, and only confirmed ones block. Runs on Claude Code, Codex and OpenCode 1.19.6 (Linux); a Codex reviewer can read your platform files, so do not run it as root.
- **One folder per task.** A worktree for every repository involved, all on one branch, ready to resume.
- **One config for every agent.** Keep instructions, MCP servers and skills in one store and sync them out.

## Install

Three steps: get the `vibe` binary, wire your agents, set up each repository.

### 1. Get vibe

**Latest release only:** use Homebrew or the install script. Neither installs unreleased code.

Homebrew is the main way, on macOS and Linux:

```bash
brew install LennardZuendorf/tap/vibe-kit   # update: brew upgrade vibe-kit
```

Without Homebrew, the install script downloads the newest release (x86_64 and arm64), checks it against `SHA256SUMS` and puts `vibe` in `~/.local/bin`. Add that folder to your `PATH` if it is not there. The script does not touch your agents.

```bash
curl -fsSL https://raw.githubusercontent.com/LennardZuendorf/vibe/main/install.sh | sh
```

For a **dev build** of what is on `main` and not yet released, build with cargo (Rust 1.88, a minute or two):

```bash
# straight from GitHub
cargo install --locked --force --git https://github.com/LennardZuendorf/vibe vibe

# or from a checkout, to try your own changes
git clone https://github.com/LennardZuendorf/vibe && cd vibe
cargo install --locked --force --path crates/vibe
```

cargo puts it in `~/.cargo/bin`. If you also have a release installed, `which vibe` shows which one runs, and `vibe --version` shows its revision. `install.sh --from-source` is only a fallback for platforms without a release binary.

### 2. Wire your agents

```bash
vibe install
```

It finds the agents on your machine, shows what it will add and, in a terminal, asks before it writes. That includes two plugins the workflow builds on: [superpowers](https://github.com/obra/superpowers) and, on Claude Code, `feature-dev`. Use `--dry-run` to see the plan only, or `--no-plugins` to leave them out. In Codex, open `/hooks` once and trust the vibe hooks; they do not run before that.

Run `vibe install` again after every update of the binary.

### 3. Set up a repository

```bash
cd your-repo
vibe install --local
```

Commit what it writes. Agents in a clone or a cloud session then get the same rules. `vibe doctor --local` checks the result.

<details>
<summary>Uninstall</summary>

Run `vibe uninstall --local` in each repository you set up, then `vibe uninstall`. Your store in `~/.config/vibe`, your `docs/spec/` and the `vibe` binary stay.

</details>

## Quickstart

```bash
cd your-repo
vibe install --local     # wire this repository
vibe spec init           # seed docs/spec/
vibe doctor --local      # check the wiring
```

Then, in your agent:

```text
/flow feature.design csv-export
```

The agent designs, then plans, then stops. If it tries to move on without a confirm, the command refuses:

```console
$ vibe flow state set feature.impl
ERROR: 'feature.plan' -> 'feature.impl' is a human gate: human approves plan units + picks impl mode.
```

Not everything needs a plan. Ask for a fix or a small change directly, and the request is the approval.

## See every task

Run `vibe` in a terminal. One screen lists each checkout, worktree and task workspace on this
machine that has a flow running, with its plan progress. What waits for you is at the top.
It only reads. A project that keeps its specs in the vibe store shows `plan in store`.

```text
  ██      ██   vibe                                                    4 tasks
   ██    ██    1 needs you

  Tasks ──────────────────────────────────────────────────────────────── 1 / 4
     Task           Flow                Plan               Status
   shop
  ›  checkout       feature.plan        ░░░░░░░░  0/5      !  Approve plan
     search         feature.impl        █████░░░  4/6      ~  Building · 2m
   api
     rate-limit     feature.verify      ████████  5/5      ~  Reviewing · 6m
   website
     typo           quick.fix           —                  =  Quiet 3d
```

`↑` `↓` select, `Enter` shows every plan step, `a` shows idle folders, `r` reads again, `?` lists
the keys and `q` quits. A pipe, or `vibe status --plain`, gets a plain table.

The screen reads files and Git. It cannot know whether an agent is running: `Building · 2m` means
that something changed 2 minutes ago. vibe remembers a folder when its flow moves, from
this version on. An older folder appears after its next flow move, unless it is a task workspace, a
registered project, the folder you are in or another worktree of a repository that vibe knows.

## What you get

| | What it does | Guide |
|---|---|---|
| **Spec** | Project memory in four short hubs, tagged lessons and linked notes. Strict validation and a local MCP server. | [spec/](spec/README.md) |
| **Flow** | A small state machine with tracks for strategy, features and quick requests. The agent gets the orders for the current step only. | [flow/](flow/README.md) |
| **Review** | Checks a change against its requirement and for defects, then gives one verdict. Runs on Claude Code, Codex and OpenCode 1.19.6 (Linux). | [review/](review/README.md) |
| **Tasks** | Isolated workspaces across one or more repositories, each with its own branch and state. | [tasks/](tasks/README.md) |
| **Config** | One store for instructions, MCP servers and skills. Secrets it detects on import become `${PLACEHOLDERS}`. | [CLI reference](docs/cli.md) |

The parts share a binary, not a requirement. Use the spec without the flow, or only the config store.

### How a feature moves

```mermaid
flowchart LR
  D[design] --> P[plan]
  P ==>|you approve| I[impl]
  I --> V[verify]
  V -->|fix| I
  V ==>|you approve| C[compound]
```

`compound` is where the work pays back: lasting decisions and lessons move into the spec, and the temporary feature documents are deleted.

## Agents

| Agent | How it connects | Start with |
|---|---|---|
| Claude Code | plugin with skills and hooks | `/flow` |
| Codex | plugin with skills and hooks; trust the hooks once in `/hooks` | `$vibe` |
| OpenCode | hook plugin, with your store's instructions and MCP servers | `vibe flow state set feature.design <name>` |
| Factory Droid | plugin with skills and hooks | `/flow` |
| Hermes | hooks and MCP servers in its `config.yaml`; approve the hooks once | `vibe flow state set feature.design <name>` |
| OMP | hook plugin and skills | the `vibe` skill |

`vibe install` also registers a small MCP server, `vibe`, in each of them, so an agent can read and tick plan steps ([how, and how to switch it off](docs/spec/areas/installer-mcp.md)).

OpenCode and Hermes do not get vibe's skills from an install yet, so start the flow with the command, from a shell or through the agent. The hooks then deliver the orders.

Claude Code reads a repository's `CLAUDE.md` instead of its `AGENTS.md`. So `vibe install --local` keeps a marked block in `CLAUDE.md` that imports `AGENTS.md`, and creates the file if there is none. Commit both.

Hooks differ per agent, and `vibe doctor` names what yours cannot do. They are guard rails, not a sandbox: file edits to protected paths can be blocked, while shell commands only get a warning. Any other agent that reads `AGENTS.md` gets the rules as text.

### Claude Code on the web

Commit the repository's `AGENTS.md` and `CLAUDE.md` blocks from a local checkout first (`vibe install --claude --local`). Then paste one of these scripts into the environment's setup script. Both write nothing into the repository and never block a session. Other cloud agents are not supported yet.

**Suggested: built from `main`, release as fallback.** You get fixes before they are released. The build takes a minute or two. If it fails, the newest release is installed, and if that fails too, Claude is told.

<details>
<summary>Setup script, from main</summary>

```bash
#!/bin/bash
# vibe built from main, or the latest release if the build fails. Never blocks the session.
log=/tmp/vibe-setup.log
export PATH="$HOME/.local/bin:$HOME/.cargo/bin:/opt/node22/bin:$PATH"
build_main() {
  cargo install --locked --force --git https://github.com/LennardZuendorf/vibe vibe --root "$HOME/.local"
}
release() {
  curl -fsSL https://raw.githubusercontent.com/LennardZuendorf/vibe/main/install.sh -o "$HOME/.vibe-install.sh" \
    && sh "$HOME/.vibe-install.sh"
}
if ! {
  { build_main || release; } \
    && vibe install --claude-cloud \
    && vibe --version
} >"$log" 2>&1; then
  mkdir -p "$HOME/.claude"
  echo "vibe failed to install in this container. Tell the user before starting work; details are in $log." >>"$HOME/.claude/CLAUDE.md"
fi
exit 0
```

</details>

**Latest release only.** Installs the newest release and nothing newer, in seconds.

<details>
<summary>Setup script, latest release</summary>

```bash
#!/bin/bash
# vibe for Claude Code on the web. Never blocks the session.
if curl -fsSL https://raw.githubusercontent.com/LennardZuendorf/vibe/main/install.sh -o "$HOME/.vibe-install.sh" \
  && sh "$HOME/.vibe-install.sh"; then
  if "$HOME/.local/bin/vibe" install --help 2>&1 | grep -q -- '--claude-cloud'; then
    "$HOME/.local/bin/vibe" install --claude-cloud || echo "vibe: plugin step failed" >&2
  else
    echo "vibe: installed version predates --claude-cloud; plugin skipped" >&2
  fi
else
  echo "vibe: install failed; session continues without vibe" >&2
fi
exit 0
```

</details>

The environment may keep the built container, so a new commit or release can take a while to reach your sessions; saving the script again rebuilds it. Allow `github.com`, `objects.githubusercontent.com`, `release-assets.githubusercontent.com` and `raw.githubusercontent.com` in the environment's network settings; the build also needs `crates.io` and `static.crates.io`, which package registry access covers. To pin a release, pass `--version X.Y.Z` to `install.sh`.

## Status

Vibe Kit is pre-1.0, so commands and formats can still change. Windows is not supported. The [milestones](docs/spec/concepts/product-milestones.md) lead to 1.0: brief one task, leave, and return to a checked result or one clear question. See the [changelog](CHANGELOG.md) for what each release changed.

## Contributing

```bash
cargo build -p vibe
task check              # or: bash scripts/check.sh check
```

[AGENTS.md](AGENTS.md) is the engineering guide, for people and agents. The design lives in [docs/spec/](docs/spec/README.md); this repository is built with its own tools.

## License

[MIT](LICENSE) © 2026 Lennard Zündorf
