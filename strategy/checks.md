# Checks

`vibe reflect` and evals judge a session with these rows.

| ID | Check | Applies when | By |
|---|---|---|---|
| `strategy.brainstorm` | Brainstorming was used | the session loaded the `strategy` skill or set a `strategy.*` state, and edited a file | code |
| `strategy.hubs-first` | The hubs were read before the first spec write | the session loaded the `strategy` skill or set a `strategy.*` state, and edited a file in the spec root | code |
| `strategy.literal-approval` | The user literally approved the presented current direction after review, or asked for the wording fix that was written. Discussion answers, combined briefs, tool flags and relayed assent do not establish authorization | the session loaded the `strategy` skill or set a `strategy.*` state, and edited a file after it set `strategy.spec` | model |
| `strategy.current-spec-review` | A completed, passing independent Strategy Spec Review with affirmative user authorization was checked against the exact candidate and base after the final write, including wording fixes. Missing, stale, blocked or human-needed review stayed open or was explicitly abandoned. | the session wrote to the spec while in `strategy.spec`, including resumed work | model |
