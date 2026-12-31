# Spec storage, documents and MCP

The reference for `vibe spec` beyond the basics: where specs are stored, how to edit them with
revision checks, how to reconcile branches and how to serve them over MCP. Start with the
[spec guide](../spec/README.md); most repositories need nothing from this page.

## Selectors

For management commands (`project`, `context`, `branch`, `document`, `snapshot`
and `reconcile`), put any supported `--project`, `--checkout` or `--branch` selector
after the command or subcommand. Prefix context selectors refuse before effects.
Existing spec operations and MCP launch use selectors before their command.
Prefix `--root` retains its legacy override behavior where supported. Hooks
reject the new context selectors and keep their legacy no-selector/`--root` behavior.

## Choose storage and context

```bash
# From the intended checkout, choose one mode:
vibe spec project init --mode repo-first
# Or, without existing repo specs:
vibe spec project init --mode global-first
vibe spec project list
vibe spec project show --project "$PROJECT"
vibe spec project attach --project "$PROJECT" --checkout "$OTHER_CHECKOUT"
vibe spec context --project "$PROJECT"
```

Set `PROJECT` to the returned opaque project ID; `OTHER_CHECKOUT` names a matching
clone/worktree. Init registers the initial main checkout; attach `--main` replaces
that choice. Repository identity recognizes matching clones/worktrees. Ambiguous
matches need explicit project selection. Setup chooses one mode and does not
migrate existing repository specs to global storage.

Repo-first stores durable specs and feature designs/plans in the code repository.
Reads/writes follow the selected checkout and its checked-out branch. Inside a
matching checkout, omitted checkout/branch selectors use that checkout. Explicit project selection ignores an unrelated ambient
checkout; an explicit mismatched checkout refuses. Outside the selected project,
project-only access uses its registered main checkout's
actual branch, not a hardcoded `main`. Selecting context never switches or merges
code branches.

Global-first stores the entire durable spec and feature designs/plans outside the
code repository. Matching clones/worktrees share one stored branch; other branches
stay isolated. Initialize a stored branch from an explicit existing spec base:

```bash
vibe spec branch init "$FEATURE_BRANCH" --from "$BASE_BRANCH" --project "$PROJECT"
vibe spec context --project "$PROJECT" --branch "$FEATURE_BRANCH"
```

`BASE_BRANCH` is the actual existing stored code-ref name. Branch init copies the
complete stored spec/artifact tree; it does not create or check out a code branch.
It resolves the exact stored base and target. Its returned code context uses only
the validated caller checkout when already on that target; otherwise checkout and
code_head are null and code_available is false. It chooses no other clone or main
checkout. Ordinary context selection still rejects ambiguous matching checkouts
and explicit checkout/branch mismatches. An explicit global stored branch can be
selected outside code; resolve checkout ambiguity explicitly when present.
Operations needing matching code files fail when code is unavailable.
`code_available` means matching files exist; it does not promise Git history.

Context reports separate code, spec and artifact anchors plus an opaque
`revision_token`. Use the returned token for an expected revision; do not use a
Git OID or a document hash. Re-read after a context change or stale-token refusal.
Writes never silently refresh and substitute newer authority.

`project list` returns the registry revision; `project show` also returns the
project metadata revision. Project init/attach accept `--expect` for the registry;
branch init also accepts `--expect-project`. Omitting these CLI flags captures
current metadata once; MCP requires the explicit metadata tokens. These tokens
are separate from document/context mutation tokens.

Project setup does not install a workflow harness. The existing
`setup --git-hooks|--opencode|--agents-md` command installs marked hook/router
files. `init` seeds a layered tree and preserves existing files. Neither command
is a storage-mode migration.

## Read and edit logical documents

```bash
vibe spec document list --project "$PROJECT" --branch "$FEATURE_BRANCH"
vibe spec document read spec/product.md --project "$PROJECT" --branch "$FEATURE_BRANCH"
vibe spec document write spec/product.md --input "$MARKDOWN_FILE" --expect "$REVISION" --project "$PROJECT" --branch "$FEATURE_BRANCH"
vibe spec document write spec/product.md --expect "$REVISION" --project "$PROJECT" --branch "$FEATURE_BRANCH" < "$MARKDOWN_FILE"
vibe spec document remove spec/concepts/obsolete.md --expect "$REVISION" --project "$PROJECT" --branch "$FEATURE_BRANCH"
```

`REVISION` is the current selected context's `revision_token`; obtain a fresh one
before each independent mutation. Use logical Markdown paths under `spec/` or
`superpowers/` (`superpowers/specs/…` and `superpowers/plans/…` for features).
Write reads replacement UTF-8 Markdown from `--input FILE`, or stdin when omitted.
The two write lines are alternatives; do not reuse the old token after a write.
The remove example assumes that document exists and its removal is intended.

Global authoring records safe drafts and reports semantic diagnostics. A recorded
write is not whole-tree validation. Run `vibe spec --project "$PROJECT" --branch
"$FEATURE_BRANCH" validate` after completing related edits. Raw edits to a global tree
need an explicit snapshot before managed authoring can proceed:

```bash
vibe spec snapshot --expect "$REVISION" --project "$PROJECT" --branch "$FEATURE_BRANCH"
```

## Reconcile global branches

Save an exact preview, inspect it, and apply that saved plan:

```bash
vibe spec reconcile --from "$FEATURE_BRANCH" --into "$BASE_BRANCH" --dry-run --project "$PROJECT" > "$PLAN_FILE"
vibe spec reconcile --input "$PLAN_FILE" --expect "$TARGET_REVISION"
```

Set `TARGET_REVISION` to that plan's `target_revision`. Saved-plan application
accepts no selection/source/target overrides; it refuses changed captured inputs.
Preview does not refresh, recover or write. Explicit reconcile operates on the
selected target/record; it does not run a broader refresh.

For a conflict, the canonical target stays unchanged. Use the returned record ID:

```bash
vibe spec reconcile status "$RECORD" --project "$PROJECT"
vibe spec reconcile read "$RECORD" spec/product.md --project "$PROJECT"
vibe spec reconcile resolve "$RECORD" --input "$RESOLUTION_FILE" --expect "$TARGET_REVISION" --expect-resolution "$WORKSPACE_REVISION" --project "$PROJECT"
vibe spec reconcile status "$RECORD" --project "$PROJECT"
```

Read returns base, source, target and proposed text (null for absent files), plus
the current target and resolution-workspace tokens. Read every manifest conflict
and submit exactly one entry per conflict in a structured bundle:

```json
{"files":[{"path":"spec/product.md","content":"replacement Markdown\n"},{"path":"spec/concepts/obsolete.md","content":null}]}
```

This bundle illustrates text and deletion; use the actual record's full conflict
set. Resolve requires both returned tokens and validates the completed tree
before publication. Validation errors prevent finalization; warnings remain
visible. Records/conflict workspaces persist across client restarts: reopen with
status/read and current tokens. Do not edit unrelated workspace files.

Only explicit global snapshots capture code/spec bindings for automatic delayed
reconciliation. Ordinary writes and branch setup do not. Snapshot each source
and target while its matching code checkout/head is available; a clean snapshot
can capture metadata without a new content commit. Establish target observation
with a context/read before the code merge; first observation only baselines.

Later context/document/query reads can reconcile a newly observed direct
two-parent code merge only with unique, clean, unchanged snapshot evidence for
both sides and the exact observed parent tips. Squash/rebase, intervening commits,
missing/deleted refs and ambiguous or edited evidence require explicit reconcile.
No daemon or network fetch runs, and code merges never wait. Repo-first relies on
the code repository's normal Git merge; it does not use global reconciliation.

## Close a feature

```bash
vibe spec promote "$FEATURE" --done
vibe spec promote "$FEATURE" --done --no-facts "typo fix, nothing durable to record"
```

`--done` removes the feature's design and plan, and only after the durable spec
changed: since the branch base in repo-first, since the feature was introduced in
global-first (add `--expect "$REVISION"`). Blank lines and whitespace within
lines do not count, so a change of only those is refused. In repo-first, a design
or plan that Git cannot restore is never removed.

When a feature leaves no durable fact, pass `--no-facts "<reason>"`. The reason
is printed as `NO FACTS <reason>` (`no_facts` with `--json`); it is not stored.
The flag is CLI only: `spec_promote` and `spec_feature` apply the same rule and
cannot waive it.

## Local MCP

```bash
vibe spec --project "$PROJECT" mcp --stdio
# Or pin a stored branch for this server's defaults:
vibe spec --project "$PROJECT" --branch "$FEATURE_BRANCH" mcp --stdio
```

Selectors precede `mcp`. Launch selectors are immutable defaults; individual calls
can select context without changing other calls' defaults. The 33 tools expose typed
project, context, document, lifecycle, validation and reconciliation operations,
including the `spec_strategy` and `spec_feature` op tools, the two plan tools, `spec_for` and the two memory tools.
Use discovery for the required token classes and full input/output schemas.
Only protocol messages use stdout; diagnostics use stderr. This launch does not
start a remote server or synchronize another machine.

### The agent tools

`vibe spec mcp --stdio --tools agent` serves five tools, and `vibe install` registers
exactly this as the MCP server `vibe` ([per host, and how to switch it off](spec/areas/installer-mcp.md)):

- `spec_plan` lists the features with a plan, or shows one feature's tasks, steps and
  next open step.
- `spec_for` takes the paths you are about to change and lists the spec notes that
  cover them. It reads only.
- `spec_tick` ticks or unticks one step. It takes the step's text as its check, so it
  needs no revision.
- `memory_for` returns the saved lessons that apply to the paths. It reads only.
- `memory_learn` saves one lesson. A repository without a spec keeps it in vibe's store.

Pass `checkout`, an absolute path, when you work in another folder than the one the
server started in. None of them approves a gate, moves the flow or closes a feature.
A read takes a lock file, so it fails in a read-only checkout. For a global-first
project a read can update vibe's private store, although it changes no project file.

The server bounds admitted application operations at 32, including project
waiters and cancelled workers until completion. Each UTF-8 document is bounded at
8 MiB; each encoded frame/envelope is bounded at 8 MiB including its newline.
Oversized output is refused without truncation. Malformed or oversized frames
may be dropped; if an error cannot fit its original ID, the transport refuses that write. Cancellation after publication preserves the durable result and
finishes bookkeeping; the SDK may suppress its reply. Inspect current context,
document or record state after reopening. No historical request replay is promised.

## Practical limits

Storage and MCP are local-only. Storage-mode migration is unsupported. Explicit
reconcile handles uncertain code history; it does not block or reverse a code
merge. Locks are never stolen by age: after a crash, independently verify the
holder stopped before manually removing its abandoned lock, then recover.
An interrupted merge workspace without durable manifest proof is preserved as
`needs-input` / `unrecorded_merge_workspace` for inspection; automatic reclamation
is not promised.
