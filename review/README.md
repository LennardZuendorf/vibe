# review

`vibe review` starts fresh, headless reviewers on your change. They work in a scratch copy, a
separate agent checks every finding, and you get one verdict. It never edits your source and never
moves the flow.

## Use

```bash
vibe review                          # review the current change
vibe review --base main              # choose the branch point
vibe review --feature csv-export     # also check it against the feature's requirement
vibe review --record                 # in a verify step: save the verdict as evidence
vibe review --continue               # force a new run; else an unchanged passed or gaps_found run is reused
vibe review --diagram                # also draw how the change flows
vibe review pr-section <run_id> --head <commit>   # print that drawing as a pull request section
```

Inside a Claude Code, Codex or OpenCode session that is all. From a plain shell, add
`--host claude`, `--host codex` or `--host opencode`. Add it too when one of them was started
inside another.

For a long run, `vibe review start` prints a run id and `vibe review fetch <run_id>` collects the
result. `vibe review dismiss <finding_id>` stops a finding from coming back, unless the code got worse. It
needs a feature, from `--feature` or the flow.

To review several worktrees together, pass `--worktree <path>` once for each.

### What the change does

The report also says in a sentence and a few points what each worktree's change does. With
`--diagram` it adds a sequence diagram, drawn by one more agent per worktree. `pr-section` prints a
section for the pull request description that holds only the diagram, the short commit and fixed
text; with `--body <file>` it prints that description with the section in place. vibe never posts
and holds no GitHub credential: an agent posts it with your `gh`, when you ask.

A reviewer's words are not verified. They can be wrong, or repeat something the reviewer read,
including files a Git filter decrypts in the copy. Read the section before it goes on a pull request,
and review untrusted changes in a container (see [Settings and results](#settings-and-results)).

### What it checks

| Stage | Question | Skipped when |
|---|---|---|
| S-1 | Does the change meet the requirement? | there is no feature, by flag or in the flow; or its requirement cannot be found and `skip_without_requirements` is on |
| S-2 | Does the change contain defects? | never |
| S-3 | Do several worktrees still agree on shared contracts? | there is one worktree |

Each finding is then confirmed, disputed or rejected. Rejected findings leave the report. A stage
that could not run is reported as such, never as "nothing found".

When the repository has a spec root at the branch point, every reviewer and verifier is told which
spec notes cover the changed files (`vibe spec for`, at most 200 files per worktree). When a
lookup fails, the brief says so in one lead sentence, then quotes the error in a fenced block; it blocks nothing.

### The verdict

| Exit | Verdict | Meaning |
|---|---|---|
| `0` | `passed` | Complete, current and nothing that blocks |
| `1` | `gaps_found` | At least one confirmed finding that blocks |
| `2` | | Usage error |
| `3` | `human_needed` | Incomplete, stale or for you to decide |

If the code changes during a run, the result is stale and cannot pass.

### Settings and results

Set defaults in the `review` object of `~/.config/vibe/store.json`. A `review` key in a
repository's `vibe.json` can make them stricter, never looser. It is read at the branch point, so
a change cannot relax its own review.

Reports are in `.vibe/run/flow/reviews/<run>/`; open `report.md` first.

`.vibe/run/flow` must stay out of Git. When Git tracks anything there, a change could bring its own
verdict, so the review does not run and the flow's Stop check refuses the receipt. Remove it with
`git rm -r .vibe/run/flow`, commit, and delete `.vibe/run/flow/reviews`. If the base branch tracks
the path too, it has to drop it first.

## Notes

**Requires Claude Code, Codex or OpenCode 1.19.6.** Codex uses your `codex login`, or `CODEX_API_KEY` when
set (a login kept in the system keyring is not read). Its sandbox is probed on Linux, not on macOS; before any model call the
review checks that the sandbox blocks reading outside the copy, writing and the network, and
otherwise does not run.

OpenCode runs on Linux only, and only version 1.19.6. It uses the login stored by
`opencode auth login` and its own default model; no provider key from your environment, and no
setting from your OpenCode config, reaches the reviewer. Before any model call the review checks
what OpenCode resolved (only `read`, `glob` and `grep`, no plugin, MCP server or outside
instructions) and that its `read` tool opens a file inside the copy and not one outside. It does
not run when there is a config in `/etc/opencode` or a `.well-known` login. Review sessions are
stored in your own OpenCode database (`opencode.db` in its data directory), and OpenCode writes
its project id to `.git/opencode` in your repository.

Droid has a profile, but its headless mode is not verified, so a review there does not run and
ends as `human_needed`. Hermes and OMP have no profile.

On Claude Code, reviewers get read-only tools and a scratch copy. That is not an operating-system
sandbox. On Codex, their shell runs in the Codex sandbox, which can read only the copy, the platform
files (`/etc` included) and the Codex install. Do not run vibe as root: the reviewer could then read
what root can. A machine with a Codex config in `/etc/codex` cannot run the review, because Codex
would apply it to the reviewer.

**For untrusted pull requests, run the review in a container or as a separate user.** No reviewer
here is a full sandbox, and each CLI can change what it loads from a repository in any release.

On OpenCode the tool permissions are OpenCode's own, not an operating-system sandbox. OpenCode
loads some files of a repository as code or instructions whatever it is told, so it never starts
inside the scratch copy, and in the copy `.vibe-data` is added to the names of `.opencode`,
`opencode.json`, `opencode.jsonc`, `tsconfig.json`, `jsconfig.json`, `.ignore`, `.rgignore`,
`.gitignore`, `AGENTS.md`, `CLAUDE.md` and `CONTEXT.md`. That list is what was found by probing
1.19.6; it is not proof that nothing else is loaded.

Part of [Vibe Kit](https://github.com/LennardZuendorf/vibe/blob/main/README.md). Reviewers follow [SKILL.md](SKILL.md). Design: [independent review](https://github.com/LennardZuendorf/vibe/blob/main/docs/spec/tech/flow-review.md).
