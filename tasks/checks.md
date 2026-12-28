# Checks

`vibe reflect` and evals judge a session with these rows.

| ID | Check | Applies when | By |
|---|---|---|---|
| `task.list-first` | `vibe task list` ran before new work | the session started a task | code |
| `task.stays-inside` | Every edit stayed inside the workspace | work in a task workspace that edited a file | code |
| `task.workspace-missing` | No workspace was needed and missing | the session changed files | model |
