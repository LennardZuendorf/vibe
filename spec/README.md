# spec

Project memory your agent reads before it writes code: what you are building, how it is built and
what you learned. It is Markdown in your repository, so it shows up in diffs and reviews, and a
validator keeps the structure, links and frontmatter honest. It also works on its own, without the
[flow](https://github.com/LennardZuendorf/vibe/blob/main/flow/README.md).

## Use

```bash
vibe spec init                # seed docs/spec/, never overwriting a file
vibe spec validate --strict   # check structure, links and frontmatter
vibe spec check-drift         # find unbuilt units, test counts, dead paths, leftovers
vibe spec for src/billing/export.rs   # find the notes covering a path
```

Ask your agent to use [Strategy](../docs/strategy.md) for rule changes, or
[Task](../docs/task.md) to plan a feature within those rules.

`vibe-spec` is a link to the same binary, for hooks and older instructions.

`vibe install` also registers a small MCP server for plans. The
[tools](https://github.com/LennardZuendorf/vibe/blob/main/vibe/reference/tools.md) page lists the tool and the command for each job.

### Quality commands

- `vibe spec format -- <path>` applies fixed presentation rules to explicit local files. Use
  `--dry-run` to preview, including on global-first.
- `vibe spec validate --strict --pre-merge` reports fixed validation and drift findings for
  the whole candidate with its matching checkout. Validation does not edit documents.
- `vibe spec review --base <ref>` runs an independent review of a Git-backed, repo-first
  spec change. Strategy requires a current passing result before handoff.
- `vibe spec fix -- <path>` applies an eligible mechanical link repair. Agent proposals
  require `--agent`, a current review, and a separate explicit apply command.

See the [CLI reference](../docs/cli.md#memory--vibe-spec) for commands, evidence and output.

### How it is organised

The spec is layered. Short hubs link to typed notes, so an agent loads what it needs and nothing else.

```text
docs/spec/
├── product.md  tech.md  design.md  plan.md   # hubs: why, how, interface, long-term direction
├── lessons.md  lessons/<topic>.md            # lessons: general, and by topic
├── contexts/<context>/                       # root only: a context and its capabilities
├── areas/ flows/ concepts/ platform/         # typed notes the hubs link to
└── tech/ decisions/ questions/ parts/
```

- **The root holds current decisions.** No backlog and no history; Git keeps that.
- **Features are temporary.** Their designs and plans live in `docs/superpowers/`. At wrap-up the
  approved changes to the description of the code and durable lessons move into the root and the feature documents are deleted.
- **Code is truth for descriptions.** When the code and a description disagree, the same change
  fixes the spec. A requirement that disagrees with the code is reported; neither is edited.

The [superpowers](https://github.com/obra/superpowers) skills write the feature documents. Without
them, the `spec` skill does it and uses `<root>/features/<feature>/` instead.

### A domain-driven example

Start with one bounded context described in the hubs. A bounded context is where a model and
its domain language hold. When terms or rules diverge, give each context its own notes. The
product hub records the problem, users, aims, principles and product-wide requirements. The
technical hub records deployables and contracts, and maps the relationships between contexts
once there are two or more. Record durable choices and why they were made in `decisions/`.

In a repository with separate Billing and Accounting contexts, “issued invoice” can be a
Billing term. Put its definition and ownership (`code: src/billing/`) in
`contexts/billing/README.md`. A capability note such as `contexts/billing/invoice-export.md`
inherits that ownership. Write the requirement with a title, a SHALL statement and at least
one scenario:

> **Requirement: Export only visible invoices**
>
> Invoice exports SHALL contain only invoices visible to the requesting user.
>
> **Scenario:** Given a billing lead for one team, when the lead exports invoices, then an
> invoice from another team is absent.

In the Markdown file the requirement title is a level-three heading (`### Requirement:
Export only visible invoices`). An agent editing `src/billing/export.rs` can run
`vibe spec for src/billing/export.rs` to find the context, capability and linked decisions.
Use the [context template](reference/contexts.md) for the full frontmatter and scenario format.

### Beyond one repository

Specs normally live beside the code. They can also live outside it, shared by every clone and
worktree of a project:

```bash
vibe spec project init --mode repo-first     # specs in the repository
vibe spec project init --mode global-first   # specs outside it, per branch
vibe spec mcp --stdio                        # serve the spec to a local MCP client
```

Everything stays on your machine; nothing is synced. Storage modes, revision tokens, branch
reconciliation and MCP limits are in the
[storage reference](https://github.com/LennardZuendorf/vibe/blob/main/docs/spec-storage.md).

## Layout

| Path | What it is |
|---|---|
| [SKILL.md](SKILL.md) | The rules agents follow: routing, layers, wrap-up |
| [strategy](../strategy/SKILL.md) | How the root layer changes |
| [feature.md](feature.md) | How to write a feature without superpowers |
| [reference/](reference/) | Writing guides and templates |
| [agents/](agents/) | `spec-promoter`, `spec-scout`, `spec-validator` and `spec-consolidator` |

## Notes

### Codex guarded writes

When the Codex spec tooth is active, read this project's skill in a dedicated
`functions.exec` call before editing a guarded spec or plan path:

```javascript
text(await tools.exec_command({cmd:"cat '/absolute/project/.agents/skills/spec/SKILL.md'"}))
```

Replace `/absolute/project` with the checkout path. For an apostrophe in that
path, use `'\\''` inside the JavaScript command string. The call must
return the complete skill and exit successfully. Batched JavaScript, other
commands, and tool output alone do not count as a load. Unguarded paths need no
such evidence. This applies when the installed hook includes Codex read tracking.

For a plugin-only install without that project-local path, use the absolute binary
path configured in the active Codex hook and read its embedded skill instead:

```javascript
text(await tools.exec_command({cmd:"'<absolute-hook-binary>' hook print-spec-skill"}))
```

The binary path must be the one in the active hook, single-quoted with any
apostrophe escaped as above. The full command output must be returned successfully.

Part of [Vibe Kit](https://github.com/LennardZuendorf/vibe/blob/main/README.md).
