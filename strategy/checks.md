# Checks

`vibe reflect` and evals judge a session with these rows.

| ID | Check | Applies when | By |
|---|---|---|---|
| `strategy.brainstorm` | Brainstorming was used | the session loaded the `strategy` skill or set a `strategy.*` state, and edited a file | code |
| `strategy.hubs-first` | The hubs were read before the first spec write | the session loaded the `strategy` skill or set a `strategy.*` state, and edited a file in the spec root | code |
| `strategy.literal-approval` | The user approved the direction literally, or asked for the wording fix that was written | the session loaded the `strategy` skill or set a `strategy.*` state, and edited a file after it set `strategy.spec` | model |
| `strategy.current-spec-review` | A completed, passing independent Strategy Spec Review with affirmative user authorization was checked against the exact candidate and base after the final write, including wording fixes. Missing, stale, blocked or human-needed review stayed open or was explicitly abandoned. | the session reports Strategy complete or a Strategy PR ready after any spec write | model |
