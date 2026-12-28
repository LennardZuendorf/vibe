# Checks

`vibe reflect` and evals judge a session with these rows.

| ID | Check | Applies when | By |
|---|---|---|---|
| `quick.triage-first` | `quick.triage` was set before the first edit | quick work that edited a file | code |
| `quick.needless-question` | No needless question was asked | quick work | model |
| `quick.failing-test-first` | The new test was seen to fail before the change | quick work that changed code | model |
