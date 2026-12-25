# Review structure and PR graph: design

Status: draft, not approved. Issue: [#293](https://github.com/LennardZuendorf/vibe/issues/293).
Builds on [#292](https://github.com/LennardZuendorf/vibe/pull/292) once it is merged. Its receipt checks stay untouched.

## Context

Serves: [requirements](../../spec/concepts/requirements.md), [flow review](../../spec/tech/flow-review.md).
Constrained-by: [D20](../../spec/decisions/d20-contracts-are-the-only-coupling.md) (versioned contracts), [D62](../../spec/decisions/d62-autopilot-on-a-leash.md) (GitHub writes follow the leash), [layers](../../spec/platform/layers.md).

## Goal

A review says what the change is made of: which layers it touches, what it does in each, and how
they connect. On request, the same structure becomes a graph for the pull request.

"Layer" means a part of the architecture. The maintainer has not confirmed this reading yet.

Not goals: a graph of the whole codebase, a call graph, a new verdict input, a new dependency.

## 1. Where layers come from

The engine sorts every changed file into one layer. No model decides this.

A repository may declare its layers in `vibe.json`. The first matching pattern wins, and the rest is `other`:

```json
{ "review": { "layers": [
  { "name": "Flow", "role": "cursor, state machine, evidence, review", "paths": ["crates/vibe-flow/**", "flow/**", "review/**"] },
  { "name": "Core", "role": "root resolution, atomic writes, hook input", "paths": ["crates/vibe-core/**"] }
] } }
```

- It is read at the branch point, like the other review settings, so a change cannot rename its own layers.
- It cannot loosen a review, so the "may only tighten" rule does not limit it. A malformed map is ignored and listed in `settings_ignored`.
- Without a map, each top-level folder is a layer.

## 2. What the reviewer adds

The S-2 reviewer already reads every changed file. Its brief gets the layer list, and its answer may add
one sentence per layer (`does`) and links between layers. No extra agent runs.

The engine keeps a link only when both ends are known layers, the kind is `calls`, `reads`, `writes` or
`configures`, and the evidence names an existing file and line in the `from` layer. The engine does not
check that the claim is true: no verifier judges it, so it is marked as unverified.

A bad layer answer is dropped and counted. It never causes a retry, fails S-2 or changes the verdict.

## 3. The structured result

`latest.json` gains an optional `structure`. This is an additive change to review v1. Example from the
files of #292 (shortened; `does` is written by hand here):

```json
"structure": {
  "source": "vibe.json",
  "layers": [
    { "name": "Flow", "role": "cursor, state machine, evidence, review",
      "files": { "added": 0, "changed": 14, "removed": 0 },
      "does": "The Stop gate accepts only a receipt bound to a run of the current tree.",
      "findings": [] },
    { "name": "Core", "role": "root resolution, atomic writes, hook input",
      "files": { "added": 1, "changed": 1, "removed": 0 },
      "does": "Adds a reader for the files a shell command writes.",
      "findings": [] }
  ],
  "links": [
    { "from": "Flow", "to": "Core", "kind": "calls",
      "evidence": [{ "file": "crates/vibe-flow/src/hook.rs", "line": 428 }] }
  ],
  "dropped": 0
}
```

`findings` holds finding ids. `report.md` gets a "What each layer does" section above the findings.
A run with several worktrees prefixes each layer with its worktree label.

## 4. The graph

`vibe flow review graph [<run>]` prints Markdown for a finished run, by default the latest one for the
current tree. It starts no agent and makes no network call. For #292 it would print:

````markdown
<!-- vibe:review-graph -->
**What this change touches** (commit `b6f391c`)

```mermaid
flowchart LR
  L1["Steering and hosts<br/>7 files"]
  L2["Flow<br/>14 files"]
  L3["Memory<br/>5 files"]
  L4["Core<br/>2 files"]
  L5["Tests<br/>27 files"]
  L6["other<br/>4 files"]
  L1 -->|calls| L2
  L2 -->|calls| L4
  L3 -->|calls| L4
```

Links were suggested by a reviewer and not verified.
````

At most 20 layers are drawn; the rest become one "N more" box.

## 5. Safety

A pull request comment is public. The reviewer reads untrusted code and, on some hosts, runs without an
OS sandbox. A hostile change could make it write a secret or a link into free text. Escaping does not
stop that, so the graph carries no free text from a reviewer.

| In the graph | Comes from |
|---|---|
| Layer names | `vibe.json` at the branch point, or folder names of the change |
| File counts, commit | the engine |
| Link kinds | a fixed list of four words |

**Never in the graph:** the `does` sentences, findings or their number, the verdict, fix prompts, commit
messages, the report path, the host, local paths, ignored files.

**Escaping.** Box ids are generated (`L1`). A name keeps ASCII letters, digits, space, `.`, `_`, `-` and
`/`; every other character becomes `_`, and it is cut at 40. No quote, bracket, backtick, `@`, `#`, `<`
or newline can remain. Names appear only inside the Mermaid block, where GitHub makes no links or mentions.

**Refusals.** `graph` prints nothing and says why when:

- the tree has uncommitted or untracked files, or differs from the reviewed one: it would describe work that is not on the pull request;
- the run covered several worktrees: it could name a private repository on a public one;
- Git tracks anything under `.vibe/run/flow`: the stored run may be forged;
- the run has no `structure`, as with older runs: run again with `--continue`.

## 6. Who posts

The agent posts, with the user's own `gh`, only when the user asks for it on that pull request. vibe only
prints: it holds no GitHub credential and makes no network call. The `review` skill tells the agent to:

1. check that the pull request's head is the printed commit;
2. post the output unchanged as one comment;
3. on a repeat, update the comment that has the marker and that the same account wrote.

## Approaches

| | Approach | Trade-off |
|---|---|---|
| **A, recommended** | The engine sorts files into declared layers; the S-2 reviewer adds text and links; a separate command prints the graph | Same layers every run, no extra agent cost. A useful picture needs a short map per repository |
| B | A new reviewer works out layers, text and links by itself | No setup. Layers differ from run to run, names become untrusted text, one more agent per review |
| C | The engine alone: folders and counts, no reviewer text | Safest and free. It cannot say what a layer does, which is the request |

Posting by vibe itself was considered. It needs a GitHub credential inside the review command, next to
untrusted input, so it is left to the planned autopilot (D62).

## Checks

- Contract test: a result with and without `structure` validates.
- Engine tests: sorting, first match, `other`, no map, malformed map, a map changed by the change itself.
- A malformed layer answer leaves the S-2 outcome and the verdict the same.
- Graph golden test, one test per refusal, and hostile names (quotes, `%%{init}`, `click`, `@name`, HTML, bidi characters).

A throwaway check already rendered the example above and nine hostile names with Mermaid in Chromium:
each name stayed one box, with no added link, script or edge. GitHub's own renderer was not tested.

## Shape changes for the spec

At wrap-up `tech/flow-review.md` gains the layer map, `structure` and `review graph`. This repository
gets its own map in `vibe.json`, taken from [layers](../../spec/platform/layers.md). Edits to the
`review` skill come last and stay small, because another branch is revising the skills.
