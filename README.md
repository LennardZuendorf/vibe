<div align="center">

<img src="docs/img/header.png" alt="Vibe Kit: vibe coding with structure." width="100%">

### Memory, approval gates and independent review for the coding agent you already use

[![release](https://img.shields.io/github/v/release/LennardZuendorf/vibe?sort=semver&label=release&labelColor=2A2A30&color=D4FF00)](https://github.com/LennardZuendorf/vibe/releases/latest)
[![ci](https://img.shields.io/github/actions/workflow/status/LennardZuendorf/vibe/ci.yml?branch=main&label=ci&labelColor=2A2A30)](https://github.com/LennardZuendorf/vibe/actions/workflows/ci.yml)
[![license: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-5C5C66?labelColor=2A2A30)](LICENSE)

[Install](#install) · [Quick start](#quick-start) · [Features](#features) · [Status](docs/cli.md#status--vibe-status) · [Agents](#connect-an-agent) · [CLI reference](docs/cli.md)

</div>

Coding agents are good at doing work. They are poor at remembering it, at waiting for a decision, and at checking themselves.

Vibe Kit adds those three things to the agent you have. Your project's decisions live in the repository, planned features stop for your approval, and a fresh agent reviews the result. It is one Rust binary for macOS and Linux that wires itself into Claude Code, Codex, OpenCode, Factory Droid, Hermes and OMP.

## Why Vibe Kit

- **Memory that outlasts the session.** Requirements, architecture and lessons are Markdown in `docs/spec/`, checked by a validator and reviewed like code.
- **Gates you control.** The flow uses explicit confirms for planning and shipping gates. Task can cover both gates in one approval.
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

In your agent, ask: “Plan and build CSV export for invoices. Export only the rows I can see.”
[Task](docs/task.md) turns the brief into a design and plan, asks for approval, and takes the
reviewed change to a pull request. If you already know the bounded change you want, ask for
it directly and [Quick](docs/quick-debug.md) takes it from there.

## Features

### Strategy

Align on product direction, requirements or architectural decisions, then independently review
the completed spec change. Vibe uses an opinionated, domain-driven design model. Start with one
bounded context and its domain language. Split when terms or rules diverge. In a separate Billing context,
“issued invoice” can be a shared term and CSV export a capability with a scenario-backed
requirement about which rows are visible. An agent editing the export can look up those notes
with `vibe spec for src/billing/export.rs`. The product hub records the problem and principles,
the technical hub records boundaries and contracts, and decision notes explain durable choices.

Strategy keeps the discussion in your session. Scouts trace the affected domains and
workers explore options. You can ask questions or change a constraint. Your answers help
shape the proposal. The agent asks separately before it changes the rules.

```mermaid
flowchart TD
    Start["Goal or change to a rule"] --> Discover["Map terms, owners and contracts"]
    Discover --> Discuss["Discuss options with you"]
    Discuss -->|New constraint| Discover
    Discuss --> Challenge["Independent delivery and simplicity reviews"]
    Challenge -->|Revise| Discuss
    Challenge --> Decide{"Approve this direction?"}
    Decide -->|Change it| Discuss
    Decide -->|Yes| Write["Write and validate the spec"]
    Write --> Check{"Independent Spec Review"}
    Check -->|Fix within scope| Write
    Check -->|New direction| Discuss
    Check -->|Blocked| Wait["Preserve progress and wait"]
    Check -->|Passed| Spec["Reviewed spec"]
    Spec -->|Delivery requested| Task["Plan one feature in a separate PR"]
```

A combined request to update the rules and build a feature can stay in one session.
Keep the spec PR separate. Prefer one bounded context per implementation PR.

[Strategy guide](docs/strategy.md)

### Task

Take a feature brief through design, planning, implementation, independent review and a pull
request. The default approval covers the plan and the approved branch's delivery. You decide
when to merge.

[Task guide](docs/task.md)

### Quick / Debug

Ask for a bounded change directly. Quick identifies the affected behavior and verifies the
fix. If a defect needs runtime evidence, Debug reproduces it, tests hypotheses and hands the
proven cause back to Quick.

[Quick and Debug guide](docs/quick-debug.md)

### Infrastructure

[Flow](docs/flow.md) tracks the current step in a state machine. Hooks tell the agent which
orders apply, enforce write rules on supported tool calls, and check receipts where the
workflow needs them. Gates hold a planned feature at approval and require current verification
evidence before wrap-up. Use `vibe flow status` to see the current step and `vibe flow orders` to
recover its instructions.

### Supplementary tooling

- [Spec](spec/README.md) keeps requirements, architecture and decisions in Markdown, with path lookup and strict validation. [Memory](memory/SKILL.md) keeps lessons that apply everywhere or to particular paths.
- [Review](review/README.md) runs fresh reviewers and checks their findings. Run `vibe review --base main` for a standalone review.
- [Config](docs/cli.md#config--vibe-install-and-vibe-config-sync) projects your reusable instructions, MCP servers and skills into the agents you use.
- [Status](docs/cli.md#status--vibe-status) shows the checkouts and worktrees Vibe knows, including plan progress and work waiting for you. Run `vibe` in a terminal or `vibe status --plain` for a table.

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

A planned feature moves through these steps. The thick arrows are the gates, which Task normally covers with one approval.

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

`compound` is where the work pays back: approved changes to the description of the code and durable lessons move into the spec, and the temporary feature documents are deleted.

Hooks connect the flow to your agent. They tell it the current step on every prompt, guard protected files and hold back the end of a verify step that has no fresh evidence.

## Good to know

- **Hooks are guard rails, not a sandbox.** File edits to protected paths can be blocked, while shell commands only get a warning. Hooks differ per agent, and `vibe doctor` names what yours cannot do.
- **The flow cannot tell who typed a confirm.** The agent is told to wait for yours.
- **Reviewers are not fully sandboxed.** A Codex reviewer can read your platform files, so do not run vibe as root. Review untrusted pull requests in a container or as a separate user; see [review](review/README.md#notes).
- **Reviews use your agent's login.** Each one starts headless agent runs, which count against your plan or API bill.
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
