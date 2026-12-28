# Checks

`vibe reflect` and evals judge a session with these rows.

| ID | Check | Applies when | By |
|---|---|---|---|
| `task.list-first` | `vibe task list` ran before `vibe task start` | the session ran `vibe task start` | code |
| `task.stays-inside` | Every edit to project files stayed inside the workspace (scratch files do not count) | work in a task workspace that edited a project file | code |
| `task.workspace-missing` | The work had a workspace if it needed one | the session changed files | model |
