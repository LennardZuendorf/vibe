# Checks

`vibe reflect` and evals judge a session with these rows.

| ID | Check | Applies when | By |
|---|---|---|---|
| `quick.triage-first` | `quick.triage` was set before the first edit | the session loaded the `quick` skill or set a `quick.*` state, and edited a file | code |
| `quick.needless-question` | No needless question was asked | the session loaded the `quick` skill or set a `quick.*` state, and edited a file | model |
| `quick.failing-test-first` | The new test was seen to fail before the change | the session loaded the `quick` skill or set a `quick.*` state, and edited a file that is code | model |
