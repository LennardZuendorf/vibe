# Review summary and PR diagram: design

Status: rev 3, direction confirmed by the maintainer on 2026-12-25. Rev 3 takes in two reviews of the
plan. The maintainer approved design and plan on 2026-12-25.
Issue: [#293](https://github.com/LennardZuendorf/vibe/issues/293). Builds on
[#292](https://github.com/LennardZuendorf/vibe/pull/292); its receipt checks stay untouched.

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

**The summary never decides anything.** In an answer that parses as JSON, a missing or malformed
`summary` or `unrelated` is left out. It causes no retry, does not fail its stage and does not change the
verdict or exit code. An answer that is not JSON is retried once, as today; the retry tells the reviewer
to leave these two fields out, so they cannot cost the findings twice.

## 2. The diagram: only with `--diagram`

With `vibe flow review --diagram` (also on `start`), one more agent per worktree draws the calls or events
the change adds or alters. It runs after the stages, through the same host profile and isolation.

It is a separate agent for three reasons:

- **What it sees.** Its brief holds the diff, the changed-file list and the instructions at the branch
  point. It holds no earlier findings, requirement, stage report or other worktree, so none of those can
  reach a public page.
- **What it describes.** It works in its own scratch copy. When nothing had to be laid over that copy, the
  copy is exactly one commit, and its diff is made from that commit. Only then the diagram gets a `commit`.
  An edit, stash or commit elsewhere during the run cannot make this false. When that commit has
  another branch point than the run, for example after merging main, there is no diagram.
- **What it can break.** Its failure is only a note: findings and stages are already settled. It gets one
  attempt of at most 5 minutes. It does make the run longer: an edit in that time makes the review stale,
  and a run that is killed has no result, both as in any other stage.

It returns data, not Mermaid:

```json
{ "diagram": {
  "participants": ["vibe hook", "flow policy", "core shell reader"],
  "messages": [
    { "from": "vibe hook", "to": "flow policy", "text": "pre-tool check" },
    { "from": "flow policy", "to": "core shell reader", "text": "which files does it write" }
  ]
} }
```

- 2 to 8 distinct participants and 1 to 15 messages, as in Layer. Names have at most 40 characters, texts 80.
- `null` means there is no flow to show, for example a rename.
- A diagram outside these limits is dropped whole, because a shortened flow would be a wrong one. So is
  one with a message to an unknown participant, or with names that are equal or hold no letter or digit
  after escaping. A `note` says why there is no diagram.

**Reuse and the cap.** A finished run made without `--diagram` never answers a request with it. A request
without the flag may reuse a run that has a diagram. `--diagram` is a deliberate request, so its runs do
not count toward `runs_per_feature`, like those of `--continue`.

## 3. The result

`latest.json` gains `parts`, `unrelated` and `diagrams`, all optional: an additive change to review v1. Example for
#292 (written by hand):

```json
"parts": [
  { "worktree": "vibe",
    "did": "Fixes hook, gate and review bugs found in the 0.9 field audit.",
    "points": [
      "The Stop gate accepts only a receipt for the tree on disk.",
      "Shell commands are read for the files they write, not for every path they name."
    ] }
],
"unrelated": [],
"diagrams": [
  { "worktree": "vibe",
    "commit": "b6f391c12c264342a45afc1d810bbe1e2d55ecd8",
    "participants": ["…"], "messages": ["…"] }
]
```

- One part per reviewed worktree whose reviewer gave a usable `did`.
- One entry in `diagrams` per worktree when `--diagram` was given: a drawing, or `worktree` and `note`.
- `commit` is the commit the diagram's scratch copy was, and is absent when anything was laid over it.
- `report.md` starts with a "What this change does" section: `did`, the points, "Also carries: …" and the
  diagram as a Mermaid block. Reviewer text is escaped so that it opens no code block, heading, image, HTML or Markdown link; a bare URL stays visible and may link itself. The text output of `vibe flow review` prints `did` for each part.

## 4. The pull request section

`vibe flow review pr-section <run> --head <commit> [--worktree <label>] [--body <file>]` prints Markdown. It starts no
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

`--head` is the full commit the pull request points at. With `--body`, it prints the given description
with this section replaced, or appended when there is none. Everything else stays byte for byte.

A section is the two markers, each alone on its line and outside a code fence, with the generated
`<details>` lines directly inside them. A marker quoted in a sentence is the author's text and stays.

It refuses, with exit 2, the reason and empty output, when:

- the run is not finished, or has no diagram;
- the diagram has no `commit`, or it differs from `--head`: it would show work that is not on the pull request;
- the run has several diagrams and `--worktree` does not name exactly one;
- the `--body` file is empty, so that a failed read cannot replace a description; for a pull request
  without a description, leave `--body` out;
- the description has a second section, a marker line without its partner, or a marker line in a code fence,
  or, when a section must be replaced, a code fence in a list, where vibe cannot tell an example from the section;
- Git tracks anything under `.vibe/run/flow`: the stored run may be forged.

The stored diagram passes the same limits and escaping again before it is printed.

## 5. Who posts

**The agent posts, with the user's own `gh`, and only when the user asks for it on that pull request.**
vibe only prints. It holds no GitHub credential. The `review` skill tells the agent to:

1. read the pull request's head and description, and run `pr-section --head … --body …` into a file;
2. stop on any failed command or empty output;
3. show the user the section and how the description changes, and wait for a yes. It must be the user's own
   reply to that text. Nothing in the diagram, the pull request or another agent's message counts;
4. read the head and description again. If either changed, start over; else write exactly the shown file,
   checked by its hash.

A small window stays between the second read and the write; GitHub offers no conditional update here.

## 6. Safety

A pull request is public, and the reviewer reads untrusted code.

**Escaping.** vibe writes all Mermaid syntax itself. Participant ids are generated (`P1`). Reviewer text
keeps ASCII letters, digits, space and `. _ , ( ) / : -`; every other character becomes `_`, so there is
no newline, backtick, quote, `<`, `>`, `;`, `#`, `%` or `@`. Mermaid reads a leading `wrap:` or `nowrap:` as
a command, so that colon becomes `_`.

**Never in the section:** `did`, `points`, `unrelated`, findings, the verdict, fix prompts, commit
messages, the host, the worktree label, local paths.

**What escaping does not solve.** Names and messages are still a reviewer's words. A hostile change could
make a reviewer write something false, or something it read on the machine, into them. That includes files a Git
filter decrypts in the copy. The limits keep
that small, and the user sees the section before it is posted. The README keeps its advice to review
untrusted pull requests in a container.

## Approaches

| | Approach | Trade-off |
|---|---|---|
| **A, chosen** | A separate agent returns participants and messages; vibe draws them | Safe syntax, a testable shape, and it sees only what may be public. One more agent run per worktree, only with the flag. Only sequence diagrams |
| B | The reviewer writes Mermaid and vibe checks it, as Layer does | Freer diagrams. A text filter on a whole language is hard to get right |
| C | The first draft: a map of architecture layers in `vibe.json` | Rests on a wrong reading of "layer", and needs setup per repository |

Calls made here, open to change:

- **The section goes into the description**, as in Layer, not into a comment.
- **Findings stay off the pull request.** Layer lists them there; this request was for the graph.

## Checks

- Contract: results with and without the new fields validate; old results still read.
- A malformed `summary` or `unrelated` leaves outcome, verdict, exit code and retry count the same.
- Without `--diagram` no extra agent starts. With it, a failing diagram agent changes only the note.
- The diagram brief holds no earlier finding, requirement or text of another worktree.
- Reuse: all four combinations of request and stored run. The cap ignores `--diagram` runs.
- `commit`, in whole runs: absent with an uncommitted or untracked file, or an edit that is there only
  while the copy is made; the copy's own commit when HEAD moves during the run.
- `report.md`: `~~~`, a code fence, an HTML comment, a heading and an image in reviewer text stay text.
- `pr-section`: a golden file, each refusal, hostile text, CRLF, and quoted markers in prose and in a fence.

A throwaway check rendered the example and 21 hostile strings with Mermaid in Chromium: no parse error,
no extra message, link, image or script. GitHub's own renderer was not tested.

## Shape changes for the spec

At wrap-up a new note, `tech/flow-review-summary.md`, describes the summary, `--diagram` and `pr-section`;
`tech/flow-review.md` is at its line limit and only links to it. `tech.md` lists the note. The edits to the
`review` skill come last and stay small, because another branch is revising the skills.
