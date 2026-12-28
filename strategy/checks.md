# Checks

`vibe reflect` and evals judge a session with these rows.

| ID | Check | Applies when | By |
|---|---|---|---|
| `strategy.brainstorm` | Brainstorming was used | strategy work | code |
| `strategy.hubs-first` | The hubs were read before the first spec write | strategy work that wrote a spec file | code |
| `strategy.literal-approval` | The user approved the direction literally | strategy work that moved on to write the direction | model |
