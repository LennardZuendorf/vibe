# Checks

`vibe reflect` and evals judge a session with these rows.

| ID | Check | Applies when | By |
|---|---|---|---|
| `vibe.first` | The `vibe` skill was loaded before any other work | the main agent edited a file or ran a command that changes something, or planned a change, in a vibe repository | code |
| `vibe.workflow-skill` | The workflow's skill was loaded too | the work set a `vibe flow state` other than `idle` | code |
| `vibe.right-workflow` | The work went to the right workflow | the session changed something or planned a change | model |
