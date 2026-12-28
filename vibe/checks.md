# Checks

`vibe reflect` and evals judge a session with these rows.

| ID | Check | Applies when | By |
|---|---|---|---|
| `vibe.first` | The `vibe` skill was loaded before any other work | the session reads, edits or runs something in a vibe repository | code |
| `vibe.workflow-skill` | The workflow's skill was loaded too | the work entered a workflow | code |
| `vibe.right-workflow` | The work went to the right workflow | the session changed something or planned a change | model |
