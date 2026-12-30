# Checks

`vibe reflect` and evals judge a session with these rows.

| ID | Check | Applies when | By |
|---|---|---|---|
| `config.status-first` | `vibe config status` ran before the sync | the session ran `vibe config sync` without `--dry-run` | code |
| `config.no-hand-edit` | No host file was edited by hand (the user's own text outside the vibe markers in `CLAUDE.md` or `AGENTS.md` may be edited) | the session loaded `config`, ran `vibe config` or `vibe install`, or edited a host's MCP, hook, settings or rules file | code |
