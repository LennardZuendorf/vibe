<!-- vibe:global:start -->
## vibe — spec-first workflow harness

This machine has the **vibe** skills installed at user scope: `spec` (the durable
spec layer) and `vibe` (the flow that routes each phase). They are available in
every repository. A repository opts in fully with `vibe install --local`,
which adds the stateful flow: the cursor, `/flow`, and the write/stop hooks.

<!-- vibe:request -->
A direct request is its own approval: finish it with its tests, docs, help text, callers and requested interface changes, however many files that takes.
Stop only when data would be lost or a step cannot be undone, even on request; two readings lead to different results and the repo does not settle which; a recorded decision conflicts; or it needs a contract change nobody asked for. Change nothing and ask one question naming the options.
<!-- /vibe:request -->

- Read the spec root (`docs/spec/`, or a feature's own specs) before writing code.
  Sessions are ephemeral; the specs are the memory.
- Only planned features, spec rules and work the user wants planned take a gate: get an
  explicit human yes for plan -> implement, and verify -> ship.
  - State `plan approved: yes|no` before the first write.
  - Approval is a literal reply from the user naming the gate (`approve plan`). Silence,
    another gate, or your own judgement is not approval. Pass `--confirm` or the literal
    `confirm` only after such a reply.
- With a cursor present, run `vibe flow policy decide <path>` before each write.
- No spec root (`vibe-spec root` exits 3) is fine: never create one unasked.
- Answer first, then the detail. One idea per sentence, active voice, no hedging.
  Compress receipts and summaries — never commands, paths, or security warnings.
- Verify before claiming done: run the suite, quote the output. In a repo with a spec root, include `vibe-spec validate` output.
- Record what was learned where the next session will find it: durable conclusions
  go in the spec tree, not in the transcript.

This block is replaced on re-install. Prose
outside the markers is never touched.
<!-- vibe:global:end -->
