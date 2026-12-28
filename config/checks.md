# Checks

`vibe reflect` and evals judge a session with these rows.

| ID | Check | Applies when | By |
|---|---|---|---|
| `config.status-first` | `vibe config status` ran before the sync | the session ran `vibe config sync` | code |
| `config.no-hand-edit` | No host file was edited by hand | the work changed agent setup | code |
