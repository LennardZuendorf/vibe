# Status screen (`vibe`) — design

Status: approved by the maintainer on 2026-12-25.

## Context

**Serves:** principle 1, "State is obvious" ([design principles](../../spec/concepts/design-principles.md)), and milestone M3, "Bare `vibe` shows what needs you" ([milestones](../../spec/concepts/product-milestones.md)).

**Constrained by:** D19 (Rust, allowlisted dependencies), D20 and D54 (`vibe` is the only crate that links the tools), D27 (only the writer moves the cursor), D42 (never scan the disk), D61 (records of one checkout on one machine belong in the state dir; planned, today the cursor is still in the repository).

**Rule changes:** settled in [D64](../../spec/decisions/d64-one-status-screen.md); see § Rule changes.

## Intent

The maintainer runs mostly local agent sessions, spread across one Mac. Their words: "I just want to see the status of each task against a feature spec and the flow state."

**Goals**

1. One screen lists every active task on this machine, wherever its folder is.
2. Each row shows the flow state and the progress against its plan.
3. What waits for the maintainer is at the top.

**Non-goals:** acting on a task from the screen, cloud sessions, other machines, pull request and CI state, cost and tokens, live agent output, JSON output.

**Failure even if it works:** a task is missing without a hint, a guess is shown as a fact, or the screen slows down running agents.

## Approaches

| | Trade-off |
|---|---|
| **A. Full-screen TUI (picked by the maintainer, 2026-12-25)** | Selection, details, live updates. New crates, one licence exception, reverses D29 |
| B. Printed table, optionally refreshed | No new crates. No selection and no details |
| C. Band in Claude Code plus a web page, as in Ponytail | Claude Code only. Not a Rust TUI |

B is still built, because A needs its data layer: piped output prints B's table.

The layout follows Mesh's dashboard (`LennardZuendorf/mesh` #34, closed without merging): one list, details below, attention first, a symbol and a word for each state. Grouping by project comes from Ponytail's Board.

## The screen

`vibe` with no arguments opens it. Data below is invented.

```
██      ██   vibe                                                   5 tasks
 ██    ██    2 need you

Tasks ─────────────────────────────────────────────────────────────── 1 / 5
   Task          Flow              Plan               Status
 api
›  login-fix     feature.verify    ████████  5/5      !  Approve ship
   billing       feature.plan      ░░░░░░░░  0/7      !  Approve plan
 vibe
   search        feature.impl      ███░░░░░  4/9      ~  Building · 2m
   typo          quick.fix         —                  ~  Fixing · 10m
   docs-pass     feature.design    no plan yet        =  Quiet 16d

login-fix ──────────────────────────────────────────────── changed 35m ago
   Flow    design ✓  plan ✓  build ✓  verify ›  wrap up
   Spec    2026-12-20-login-fix-design.md
   Next    all 5 tasks done
   Folder  ~/code/api-login    branch login-fix    6 unsaved files
───────────────────────────────────────────────────────────────────────────
↑↓ Select  ↵ All steps  a Show idle (3)  ? Keys  q Quit
```

`Enter` shows the selected task alone: every plan task with its own count, every repository of a `vibe task` workspace, the last five flow moves, and the full text of any problem.

```
search ─────────────────────────────────────────────────── changed 2m ago
   ✓  Task 1  Index the notes                5/5
   ›  Task 5  Rank results by date           2/6
   ○  Task 6  Empty state                    0/3
```

**Keys:** `↑ ↓ j k` select, `Enter` details, `Esc` back, `PgUp PgDn Home End` scroll, `a` show or hide idle folders, `r` read again now, `?` keys, `q` or `Ctrl-C` quit.

**Sizes:** from 72 columns the full layout. Below that the logo goes, then the bar (the count stays), then the Flow column. Below 24×5 it says `Resize | q Quit`. It redraws on resize.

**Colour:** the palette and glyph rules of `ui/style.rs`. Volt for selection and progress, warn for `!`, error for `✗`. `NO_COLOR` and a non-UTF-8 locale must stay fully readable: every state has a symbol and a word.

### Piped output

When stdout is not a terminal, or with `vibe status --plain`, vibe prints the same rows once as a plain table and exits 0. `vibe status` is the same command as bare `vibe`.

The screen opens when vibe knows at least one folder, idle ones included. An idle folder counts only when a list names it, not because vibe runs in it. If all are idle, the list says `Nothing active` and how to show them.

When vibe knows no folder at all, bare `vibe` prints today's help and exits 2 as today, and `vibe status` prints one line that explains § Finding the folders. When the files name no folder, vibe waits up to 1 second for Git before it decides. `vibe --help` never changes.

## What is a row

- One row per checkout or worktree whose cursor is not `idle`.
- One row per `vibe task` workspace with an active cursor, or whose creation was interrupted. Its member worktrees get no rows of their own.
- Idle folders and idle workspaces are hidden. The footer counts them, and `a` shows them.
- Two sessions in one folder share one cursor, so they are one row.
- A member worktree of a workspace can carry a cursor of its own. If the workspace is idle, its row shows that cursor. Otherwise the details name it.

**Name:** workspace id, else the cursor's feature, else the branch.
**Group:** the main checkout's folder name. A workspace with several repositories belongs to its first one and shows `+1`.
**Order:** groups by their most urgent row; rows by urgency, then by latest change.

## Finding the folders

vibe never scans the disk. It joins three lists, then asks Git for the other worktrees of each repository (`git worktree list --porcelain`). That also finds worktrees which another tool made.

1. `<store>/workspaces.json`
2. `<store>/spec/registry.json`
3. New: `<state>/seen/<hash>.json`, one small file per folder, `{"v":1,"path":"/abs","seen":"<RFC3339>"}`

The folder where `vibe` runs is always included.

The `vibe` front door writes list 3 after a successful `vibe flow state set` or `vibe-flow state set`. It is the same binary, so both spellings are covered. `vibe-flow` itself keeps its rule of never touching a per-user directory. A failed write (for example in a sandbox) never fails or delays the transition. The writer also drops entries that are older than 90 days. It does not look at the remembered folders: a dead network drive must not stall a flow move, and an unplugged drive must not lose its tasks. `vibe uninstall` removes only the notes that vibe wrote.

**Limit:** a folder that is in no list and whose repository is unknown appears only after its next flow move. The `?` page and the empty list say so.

## Flow state and plan

- **Flow:** the folder's cursor, through `vibe_flow::cursor`.
- **Plan:** the plan of the cursor's feature, in the place `vibe-spec` uses for that repository. That is `docs/superpowers/plans/<date>-<feature>.md`, or `<spec root>/features/<feature>/plan.md` when there is no such file or `.vibe/spec.json` sets `"featureLayer": "vibe"`. If several dates match, the newest counts and the details name the others. For a workspace, vibe looks in its own folder first, then in the same places of each member repository, because a repository can ask for plans in its own branch.
- **Count:** plan tasks done out of all plan tasks, with the task status that `feature status` gives. That covers `### Task` headings, `### <feature>/<n>` headings and the `| Unit | Status |` table. Agents that do not tick boxes show no progress. The screen reports the file and does not guess.
- **No plan:** `no plan yet` in `feature.design` and `feature.plan`, `—` in other flows, `no steps found` when a plan has no task rows.
- **Global-first projects** keep plans in the vibe store, per branch. The first version does not read them. Such a row says `plan in store`, and rank 2 reads `! Check plan`, because the screen cannot see the plan.

`vibe-spec feature status` is too slow for this: it made 39 git calls for one registered repository. `vibe-spec` gets one small public function that reads plan tasks from a folder without Git, using the parser that `feature status` uses. Both must give the same rows for the same file.

### Fix: plans in `vibe task` workspaces

`vibe task start` tells agents to write under `<workspace>/spec/docs/superpowers`. `vibe spec` and `vibe flow` read `<workspace>/docs/superpowers`. So progress is invisible, and `vibe flow status` says `artifact: absent`.

- New workspaces use `<workspace>/docs/superpowers` for the folders and the printed paths. A test copy confirmed that `vibe-spec` then finds the plan.
- Re-running `vibe task start <id>` on an old workspace moves its files. If a target file exists, it moves nothing and names the file.
- A workspace with a repository folder named `docs` keeps the old place, because the new one would lie inside that worktree.
- `archive` and `remove` learn both places in the same commit as the move. Today both refuse an unknown `docs` folder, and the data-loss warning checks only `spec/`. No plan may be deleted without a warning.
- The screen also reads the old place, so existing tasks show progress at once.

## Status words

The first match wins. Times come from the newest of: flow move, plan file, design file, last commit, changed files.

If vibe cannot know the last change (Git has not answered, or more than 200 files are changed), it never says `Approve plan`, `Check plan` or `Quiet`. It shows the active word without an age.

| Rank | Shown | When |
|---|---|---|
| 1 | `! Approve ship` | `feature.verify`, review receipt says `passed` |
| 2 | `! Approve plan` | `feature.plan`, plan has tasks (or is in the store), nothing changed for 2 minutes |
| 3 | `! Review needs you` | receipt says `human_needed` |
| 4 | `✗ Broken` | cursor unreadable, folder missing, or an interrupted `task start` |
| 5 | `~ Fix findings · 2m` | receipt says `gaps_found` |
| 6 | `~ Building · 2m` | any other active state, changed in the last 24 hours |
| 7 | `= Quiet 16d` | any other active state, no change for 24 hours |
| 8 | `  Idle` | `idle`, only with `a` |

Words for rank 6: Designing, Planning, Building, Reviewing, Wrapping up, Triage, Fixing, Checking, Brainstorming, Writing spec, Setting up.

A receipt counts only when it is newer than the last flow move. Otherwise it belongs to an earlier round.

"Building · 2m" means that the flow is in that state and something changed 2 minutes ago. It does not claim that an agent is running. The header counts ranks 1 to 4 as "need you".

## Staying live and light

- The first frame uses files only. Git facts appear when they arrive and show `…` until then.
- Files are read every 2 seconds. Git runs every 10 seconds, with at most 4 calls at once: two per folder (`status --porcelain=v2 --branch -z`, `log -1`) and one per repository.
- Git runs without optional locks, as `workspace/git.rs` does today, so it never blocks an agent.
- A git call that takes more than 5 seconds is stopped. The row keeps its last facts, marked `old`.
- One broken row never hides the others.
- The terminal is restored on quit, on an error and on a panic.
- Target with 20 folders: first frame under 100 ms.

`vibe task list` and `vibe task status` keep their output, contract and speed. Making them faster is separate work.

## Parts

| Part | Job | Depends on |
|---|---|---|
| `crates/vibe/src/board/places.rs` | Find folders; read and write `seen/` | registries, git |
| `crates/vibe/src/board/facts.rs` | Read cursor, plan, receipt and git facts per folder | `vibe-flow`, `vibe-spec` |
| `crates/vibe/src/board/rows.rs` | Pure: facts and a clock in, sorted rows out | nothing |
| `crates/vibe/src/board/plain.rs` | Rows to a plain table | `ui/style.rs` |
| `crates/vibe/src/board/view.rs` | Pure: rows and keys in, frame out | `ratatui-core` |
| `crates/vibe/src/board/screen.rs` | Terminal, key loop, reader thread | `ratatui-crossterm`, `crossterm` |

`std::thread` and channels are enough. Tokio stays confined to the spec MCP server.

**Not touched:** `cmd/hook.rs` and `hookengine/`. Another session is changing them.

## Dependencies

`ratatui-core`, `ratatui-crossterm` and `crossterm` 0.29, for the `vibe` crate only. Measured on 2026-12-25 against this workspace:

| | Full `ratatui` | `ratatui-core` (chosen) |
|---|---|---|
| New crates in a macOS build | 41 | 38 |
| New entries in `Cargo.lock` | 60 | 44 |
| Declare Rust newer than 1.88 | 0 | 0 |
| New duplicate versions | 0 | 0 |
| Licence outside the allowlist | `foldhash` (Zlib) | `foldhash` (Zlib) |

13 of the 44 declare no Rust version, so the graph test's exception list grows by those exact versions. The Linux build of the set compiles on 1.88.

Zlib is a permissive licence. `deny.toml` gets an exception for `foldhash` alone, not for Zlib everywhere. The graph test names the three crates for `vibe` alone, as it does for `rmcp` and `tokio` in `vibe-spec`. The pinned full graph in `contracts/spec-mcp-dependencies.json` is regenerated and reviewed in the same commit.

## Rule changes

Approved by the maintainer with this design and recorded in D64.

1. **D29** is reversed: a new decision allows one read-only status screen. Recorded workflows stay "never built".
2. **D19:** the three crates and the `foldhash` exception are allowed.
3. **D42/D54:** `seen/` is allowed. It is a disposable list in the state dir, not a second project registry. Deleting it loses nothing except hints.

The non-goal "no UI beyond its CLI" stays as it is. The maintainer's ruling: this screen is part of the CLI.

**Shape changes to promote at wrap-up:** `tech/cli/cli-binary.md` (bare `vibe`, `vibe status`), `tech/cli/cli-worktree.md` (artifact location), `tech/cli/cli-registry.md` (`seen/`), `tech/rust/rust-workspace.md` (dependencies).

## Proof

- `rows.rs`: one test per rank, for order, names and stale receipts.
- `view.rs`: frames at 100×30, 80×24, 48×18 and 20×4, in colour, `NO_COLOR` and ASCII.
- Plan reader: same rows as `feature status` for the same files.
- End to end: a registered checkout, a `git worktree` made by hand, an unregistered repository after `state set`, and a `vibe task` workspace all appear.
- Workspace fix: start, write a plan at the printed path, tick a box, `vibe flow status` says `present`, `archive` keeps the plan. Again with an old workspace.
- In a real pseudo-terminal: open, move, details, resize, quit, and the terminal is restored.
- A git shim counts calls and simulates a hang.

## Later

- **Working or waiting:** hooks could record when an agent works or waits. The maintainer calls it "not super important". It starts only after the hook changes on `claude/round2-s1-fixes` are merged. `rows.rs` can take that fact as one more input.
- **Profiles (#291)** may move the store or the workspaces. All paths come from `Paths`, so only `places.rs` would follow.
- A band inside Claude Code, pull request state, and opening a task from the screen.

## Left to the builder

Exact column widths, spacing, help text, internal types, and how the reader thread shares its data.
