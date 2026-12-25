# Review summary and PR diagram: design

Status: rev 2, direction confirmed by the maintainer on 2026-12-25. The plan is not approved yet.
Issue: [#293](https://github.com/LennardZuendorf/vibe/issues/293). Builds on
[#292](https://github.com/LennardZuendorf/vibe/pull/292) once it is merged; its receipt checks stay untouched.

## Context

Serves: [requirements](../../spec/concepts/requirements.md), [flow review](../../spec/tech/flow-review.md).
Constrained-by: [D20](../../spec/decisions/d20-contracts-are-the-only-coupling.md) (versioned contracts), [D62](../../spec/decisions/d62-autopilot-on-a-leash.md) (GitHub writes follow the leash).

## Goal

`vibe flow review` answers with findings and a verdict. It does not say what the change does. As in
the review of the Layer app, it should:

- say in a sentence and a few points what the change does, and what it carries that nobody asked for;
- on request, draw how the change flows, for the report and for the pull request.

Not goals: Layer's risk rating, fixed-findings count and review history; a graph of the codebase; a
new verdict input; a new dependency; a network call from vibe.

## 1. The summary: always on

The S-2 reviewer already reads every changed file of one worktree. Its answer gains an optional
`summary`, so no extra agent runs:

| Field | Holds | Limit |
|---|---|---|
| `did` | one sentence: what the change does, not how well | 300 characters |
| `points` | short points under it | 4, of 200 characters each |

`unrelated` lists what the change carries that the requirement does not ask for: at most 4 entries of
200 characters. It comes from S-1, the only stage that sees the requirement, so it is absent when S-1 did not run.

Longer text is cut and extra points are dropped. Control and invisible characters are removed.

**The summary never decides anything.** A missing or malformed `summary`, `unrelated` or `diagram` is
left out. It causes no retry, does not fail its stage and does not change the verdict or exit code.

## 2. The diagram: only with `--diagram`

`vibe flow review --diagram` (also on `start`) asks the S-2 reviewer for the calls or events the change
adds or alters. The reviewer returns data, not Mermaid:

```json
"diagram": {
  "participants": ["vibe hook", "flow policy", "core shell reader"],
  "messages": [
    { "from": "vibe hook", "to": "flow policy", "text": "pre-tool check" },
    { "from": "flow policy", "to": "core shell reader", "text": "which files does it write" }
  ]
}
```

- 2 to 8 distinct participants and 1 to 15 messages, as in Layer. Names have at most 40 characters, texts 80.
- `null` means there is no flow to show, for example a rename.
- A diagram outside these limits, or with a message to an unknown participant, is dropped whole. A
  shortened flow would be a wrong one. `diagram_note` says why there is no diagram.
- The brief asks for a diagram only when the flag is set.

A finished run without a diagram request cannot answer a request for one, so `--diagram` never reuses
such a run. A request without the flag may reuse a run that has a diagram.

## 3. The result

`latest.json` gains `parts` and `unrelated`, both optional: an additive change to review v1. Example for
#292 (written by hand):

```json
"parts": [
  { "worktree": "vibe",
    "commit": "b6f391c12c264342a45afc1d810bbe1e2d55ecd8",
    "did": "Fixes hook, gate and review bugs found in the 0.9 field audit.",
    "points": [
      "The Stop gate accepts only a receipt for the tree on disk.",
      "Shell commands are read for the files they write, not for every path they name."
    ],
    "diagram": { "participants": ["…"], "messages": ["…"] } }
],
"unrelated": []
```

- One part per reviewed worktree whose reviewer gave a usable `did`.
- `commit` is HEAD of that worktree. It is present only when the worktree had no uncommitted or untracked
  files and stayed on that commit until the run closed.
- `report.md` starts with a "What this change does" section: `did`, the points, "Also carries: …" and the
  diagram as a Mermaid block. The text output of `vibe flow review` prints `did` for each part.

## 4. The pull request section

`vibe flow review pr-section <run> [--worktree <label>] [--body <file>]` prints Markdown. It starts no
agent and makes no network call:

````markdown
<!-- vibe-review:start -->
<details><summary>How it flows (at `b6f391c`)</summary>

```mermaid
sequenceDiagram
  participant P1 as Agent host
  participant P2 as vibe hook
  participant P3 as flow policy
  participant P4 as core shell reader
  P1->>P2: shell command
  P2->>P3: pre-tool check
  P3->>P4: which files does it write
  P4->>P3: file list
  P3->>P1: warning when a file is protected
```

Drawn by a reviewer agent, not verified.

</details>
<!-- vibe-review:end -->
````

With `--body`, it prints the given description with this section replaced, or appended when there is
none. Everything outside the markers stays byte for byte. When the markers are doubled, reversed or
unpaired it refuses, so it cannot delete the author's text.

It refuses, with exit 2 and the reason, when:

- the run is not finished, or has no diagram;
- the part has no `commit`: the diagram could show work that is not on the pull request;
- the run has several parts and `--worktree` does not name one;
- Git tracks anything under `.vibe/run/flow`: the stored run may be forged.

The stored diagram passes the same limits and escaping again before it is printed.

## 5. Who posts

**The agent posts, with the user's own `gh`, and only when the user asks for it on that pull request.**
vibe only prints. It holds no GitHub credential. The `review` skill tells the agent to:

1. check that the pull request's head is the part's `commit`;
2. show the user the section and wait for a yes;
3. read the description, run `pr-section --body`, and write the output back unchanged.

## 6. Safety

A pull request is public, and the reviewer reads untrusted code.

**Escaping.** vibe writes all Mermaid syntax itself. Participant ids are generated (`P1`). Reviewer text
keeps ASCII letters, digits, space and `. _ , ( ) / : -`; every other character becomes `_`, so there is
no newline, backtick, quote, `<`, `>`, `;`, `#`, `%` or `@`.

**Never in the section:** `did`, `points`, `unrelated`, findings, the verdict, fix prompts, commit
messages, the host, the worktree label, local paths.

**What escaping does not solve.** Names and messages are still a reviewer's words. A hostile change could
make a reviewer write something false, or something it read on the machine, into them. The limits keep
that small, and the user sees the section before it is posted. The README keeps its advice to review
untrusted pull requests in a container.

## Approaches

| | Approach | Trade-off |
|---|---|---|
| **A, chosen** | The reviewer returns participants and messages; vibe draws them | Safe syntax and a testable shape. Only sequence diagrams |
| B | The reviewer writes Mermaid and vibe checks it, as Layer does | Freer diagrams. A text filter on a whole language is hard to get right |
| C | The first draft: a map of architecture layers in `vibe.json` | Rests on a wrong reading of "layer", and needs setup per repository |

Calls made here, open to change:

- **The section goes into the description**, as in Layer, not into a comment.
- **Findings stay off the pull request.** Layer lists them there; this request was for the graph.

## Checks

- Contract: results with and without the new fields validate; old results still read.
- A malformed `summary`, `unrelated` or `diagram` leaves outcome, verdict, exit code and retry count the same.
- Without `--diagram` the prompt does not mention a diagram.
- Reuse: all four combinations of request and stored run.
- `commit` is absent with an uncommitted file, an untracked file, or a commit made during the run.
- `pr-section`: a golden file, each refusal, hostile text, and a description with CRLF or odd markers.

A throwaway check rendered the example and 21 hostile strings with Mermaid in Chromium: no parse error,
no extra message, link, image or script. GitHub's own renderer was not tested.

## Shape changes for the spec

At wrap-up `tech/flow-review.md` gains the summary, `--diagram` and `pr-section`. The edits to the
`review` skill come last and stay small, because another branch is revising the skills.
