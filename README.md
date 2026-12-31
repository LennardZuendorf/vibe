<div align="center">

<img src="docs/img/header.png" alt="Vibe Kit: vibe coding with structure." width="100%">

### Memory, approval gates and independent review for the coding agent you already use

[![release](https://img.shields.io/github/v/release/LennardZuendorf/vibe?sort=semver&label=release&labelColor=2A2A30&color=D4FF00)](https://github.com/LennardZuendorf/vibe/releases/latest)
[![ci](https://img.shields.io/github/actions/workflow/status/LennardZuendorf/vibe/ci.yml?branch=main&label=ci&labelColor=2A2A30)](https://github.com/LennardZuendorf/vibe/actions/workflows/ci.yml)
[![license: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-5C5C66?labelColor=2A2A30)](LICENSE)

[Install](#install) · [Quick start](#quick-start) · [What you can do](#what-you-can-do) · [Status](#see-every-task) · [Agents](#connect-an-agent) · [CLI reference](docs/cli.md)

</div>

Coding agents are good at doing work. They are poor at remembering it, at waiting for a decision, and at checking themselves.

Vibe Kit adds those three things to the agent you have. Your project's decisions live in the repository, planned features stop for your approval, and a fresh agent reviews the result. It is one Rust binary for macOS and Linux that wires itself into Claude Code, Codex, OpenCode, Factory Droid, Hermes and OMP.

## Why Vibe Kit

- **Memory that outlasts the session.** Requirements, architecture and lessons are Markdown in `docs/spec/`, checked by a validator and reviewed like code.
- **Gates you control.** The flow does not move from plan to code, or from review to done, without an explicit confirm. The agent is told to wait for yours.
- **Review by someone else.** Headless reviewers read the diff in a scratch copy. A second agent checks each finding, and only confirmed ones block.
- **One config for every agent.** Keep instructions, MCP servers and skills in one store and sync them out.
- **Nothing to sign up for.** There is no account and no service to run. Your data is files on your machine and in your repository.

## Install

Vibe Kit runs on macOS and Linux, on x86_64 and arm64. Get the `vibe` binary with one of these methods.

**Homebrew** (recommended)

```bash
brew install LennardZuendorf/tap/vibe-kit   # update: brew upgrade vibe-kit
```

**Install script.** It downloads the newest release, checks it against `SHA256SUMS` and puts `vibe` in `~/.local/bin`. It does not touch your agents.

```bash
curl -fsSL https://raw.githubusercontent.com/LennardZuendorf/vibe/main/install.sh | sh
```

**cargo**, to build `main` yourself (Rust 1.88 or newer):

```bash
cargo install --locked --force --git https://github.com/LennardZuendorf/vibe vibe
```

Packaged installs give you the latest release; this page describes `main`, and the [changelog](CHANGELOG.md#unreleased) lists what is not released yet. If `vibe --version` shows 0.9.0, read [what that release lacks](docs/cli.md#release-090).

The script's `--from-source` flag builds with cargo only when no release binary fits your platform.

### Wire your agents

```bash
vibe install
```

It finds the agents on your machine, shows what it will add and, in a terminal, asks before it writes. That includes two plugins the workflow builds on: [superpowers](https://github.com/obra/superpowers) and, on Claude Code, `feature-dev`. Use `--dry-run` to see the plan only, or `--no-plugins` to leave the plugins out.

Run `vibe install` again after every update of the binary.

## Quick start

Set up a repository:

```bash
cd your-repo
vibe install --local     # wire this repository
vibe spec init           # seed docs/spec/
vibe doctor --local      # check the wiring
```

Commit what this writes. Agents in a clone or a cloud session then get the same rules.

Now start a feature in your agent. This is the Claude Code form; [other agents](#connect-an-agent) differ slightly.

```text
/flow feature.design csv-export
```

The agent designs, then plans, then stops. See where it is from any shell:

```console
$ vibe flow status
state: feature.plan
feature: csv-export
next: feature.impl,feature.design,idle
...
```

If it tries to start coding without a confirm, the command refuses:

```console
$ vibe flow state set feature.impl
ERROR: 'feature.plan' -> 'feature.impl' is a human gate: human approves plan units + picks impl mode.
```

Read the plan, then approve it:

```text
/flow feature.impl confirm
```

Not everything needs a plan. Ask for a fix or a small change directly, and the request is the approval. Your
agent then conducts: a `builder` agent writes the test and the code, and the main session checks the result. It
edits by itself only a docs-only change or one obvious line.

## What you can do

The parts share a binary, not a requirement. Use the spec without the flow, or only the config store.

### Keep decisions in the repository

The spec is your project's memory: four short hubs for product, tech, design and plan, with linked notes and tagged lessons. Agents read it before they write code, and a validator keeps its structure and links honest.

```bash
vibe spec validate --strict   # check structure, links and frontmatter
vibe spec lessons-for auth    # print the lessons tagged for one area
vibe spec mcp --stdio         # serve the spec to a local MCP client
```

Guide: [spec](spec/README.md)

### Move features through gates

The flow is a small state machine with tracks for features, quick requests, strategy and setup. The agent gets the orders for its current step only, so it is not handed the whole process at once.

```bash
vibe flow orders           # what the current step asks for
vibe flow state set idle   # stop; always allowed
```

Before verify, `vibe flow simplify` records a cleanup pass that ends with your tests. After your approval, `vibe flow compound` wraps the feature up in one command.

Guide: [flow](flow/README.md)

### Find a cause that reading cannot show

For a defect whose cause you cannot read from the code, the `debug` skill sends a `debugger` agent. It
reproduces the failure, adds marked probes, counts the runs and hands back a proven cause. It fixes
nothing: `quick` does that. In Claude Code, start it with `/vibe:debug <symptom>`.

`vibe debug` keeps the session and counts the runs, so the counts do not rest on the agent's word. No
step into verify goes through while the search finds a probe.

Guide: [debug sessions and probes](docs/flow.md#debug-sessions-and-probes)

### Get a second opinion on a change

Fresh reviewers check your change against its requirement and for defects, then give one verdict. The report also says what the change does. They never edit your source. Reviews run on Claude Code, Codex, and OpenCode 1.19.6 on Linux.

```bash
vibe review --base main              # review the change since main
vibe review --feature csv-export     # also check it against the feature's requirement
vibe review --diagram                # also draw how the change flows
```

From a plain shell, name the reviewer with `--host claude`, `--host codex` or `--host opencode`.

Guide: [review](review/README.md)

### See every task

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

### Work on several repositories at once

A task is one folder with a Git worktree for each repository, all on one branch. Your main checkouts stay as they are, and an interrupted task resumes where it stopped.

Register each repository once, from its checkout, with `vibe spec project init --mode repo-first`. Then:

```console
$ vibe task start login-fix --repo api --repo web --brief "Fix the login redirect"
$ vibe task list
ID         STATE  FLOW            FEATURE    REPOS  UNCOMMITTED  AGE
login-fix  ready  feature.design  login-fix  2      0            0d
```

Guide: [tasks](tasks/README.md)

### Configure every agent in one place

One store in `~/.config/vibe` holds your instructions, MCP servers and skills, and vibe writes them into each agent's own format. Secrets it detects on import become `${PLACEHOLDERS}`.

```bash
vibe config import-mcp servers.json   # add MCP servers to the store
vibe config sync                      # write the store into every agent
vibe config status                    # show what has drifted
```

Guide: [CLI reference](docs/cli.md#config--vibe-install-and-vibe-config-sync)

## Connect an agent

`vibe install` wires every agent it finds. To wire only one, name it:

```bash
vibe install --claude           # this machine
vibe install --claude --local   # this repository
```

Start a new Claude Code session and type `/flow`, or just ask for a change. For the other agents:

| Agent | Flag | How it connects | Start with |
|---|---|---|---|
| Claude Code | `--claude` | plugin with skills and hooks | `/flow` |
| Codex | `--codex` | plugin with skills and hooks; trust the hooks once in `/hooks`, they do not run before that | `$vibe` |
| OpenCode | `--opencode` | hook plugin, with your store's instructions and MCP servers | `vibe flow state set feature.design <name>` |
| Factory Droid | `--droid` | plugin with skills and hooks | `/flow` |
| Hermes | `--hermes` | hooks and MCP servers in its `config.yaml`; approve the hooks once | `vibe flow state set feature.design <name>` |
| OMP | `--omp` | hook plugin and skills | the `vibe` skill |

`vibe install` also registers a small MCP server, `vibe`, so an agent can read and tick plan steps ([how, and how to switch it off](docs/spec/areas/installer-mcp.md)).

OpenCode and Hermes do not get vibe's skills from an install, so start the flow with the command, from a shell or through the agent. The hooks then deliver the orders. Any other agent that reads `AGENTS.md` gets the rules as text.

Claude Code reads a repository's `CLAUDE.md` instead of its `AGENTS.md`. So `vibe install --local` keeps a marked block in `CLAUDE.md` that imports `AGENTS.md`, and creates the file if there is none. Commit both.

### Claude Code on the web

A web session starts in a fresh container, so the environment's setup script installs vibe. Copy one of the two scripts from [Claude Code on the web](docs/claude-code-web.md). Other cloud agents are not supported.

## How it works

Work moves through the flow one step at a time. The thick arrows are the gates.

```mermaid
%%{init: {"theme":"base","flowchart":{"curve":"basis","subGraphTitleMargin":{"top":6,"bottom":14},"nodeSpacing":40,"rankSpacing":40,"padding":14},"themeVariables":{"fontSize":"14px","primaryColor":"#52525B","primaryTextColor":"#FAFAFA","primaryBorderColor":"#71717A","lineColor":"#71717A","textColor":"#FAFAFA","edgeLabelBackground":"transparent","clusterBkg":"transparent","clusterBorder":"#71717A","titleColor":"#71717A"},"themeCSS":".node rect{rx:14px;ry:14px}.cluster rect{rx:18px;ry:18px}.edgeLabel,.edgeLabel p,.edgeLabel span{color:#8B8B93;background:transparent}.edgeLabel rect,.labelBkg{background:transparent;fill:transparent}.edgeLabel foreignObject{translate:0 -11px}"}}%%
flowchart LR
    design("design") --> plan("plan")
    plan ==>|"you approve"| impl("impl")
    impl --> verify("verify")
    verify -->|"fix"| impl
    verify ==>|"you approve"| compound("compound")
```

Some moves also need a receipt: entering verify needs a simplify pass, and leaving a feature's verify step needs a current review.

`compound` is where the work pays back: lasting decisions and lessons move into the spec, and the temporary feature documents are deleted.

Hooks connect the flow to your agent. They tell it the current step on every prompt, guard protected files and hold back the end of a verify step that has no fresh evidence.

## Good to know

- **Hooks are guard rails, not a sandbox.** File edits to protected paths can be blocked, while shell commands only get a warning. Hooks differ per agent, and `vibe doctor` names what yours cannot do.
- **The flow cannot tell who typed a confirm.** The agent is told to wait for yours.
- **Reviewers are not fully sandboxed.** A Codex reviewer can read your platform files, so do not run vibe as root. Review untrusted pull requests in a container or as a separate user; see [review](review/README.md#notes).
- **Reviews use your agent's login.** Each one starts headless agent runs, which count against your plan or API bill.
- **`vibe task remove` deletes unsaved files.** It lists uncommitted files, ignored files and the files in `docs/` and `spec/`, then deletes them without asking. Use `vibe task archive` to keep designs, plans and specs, and commit any code you want to keep.
- **House rules apply everywhere.** `vibe install` gives Claude Code, Codex and OpenCode one page of working rules for every repository on the machine. Add your own in `~/.config/vibe/AGENTS.md`.
- **Commands and file formats can change between releases.** The [changelog](CHANGELOG.md) lists each change.
- **Windows is not supported.**

To remove vibe, run `vibe uninstall --local` in each repository you set up, then `vibe uninstall`. Your store in `~/.config/vibe`, your `docs/spec/` and the `vibe` binary stay.

## Documentation

| Page | What it covers |
|---|---|
| [CLI reference](docs/cli.md) | Install options, hosts and scopes, every concern's commands |
| [Flow reference](docs/flow.md) | Injected text, `vibe.json` and the write policy |
| [Spec storage](docs/spec-storage.md) | Specs outside the repository, branches and MCP limits |
| [Claude Code on the web](docs/claude-code-web.md) | Setup scripts for cloud sessions |
| [Design spec](docs/spec/README.md) | How Vibe Kit itself is designed |

## Contributing

```bash
cargo build -p vibe
task check              # or: bash scripts/check.sh check
```

[AGENTS.md](AGENTS.md) is the engineering guide, for people and agents. This repository is built with its own tools. Report bugs in the [issues](https://github.com/LennardZuendorf/vibe/issues).

## License

[Apache-2.0](LICENSE) © 2026 Lennard Zündorf
