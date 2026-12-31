# Checks

`vibe reflect` and evals judge a session with these rows.

| ID | Check | Applies when | By |
|---|---|---|---|
| `quick.triage-first` | `quick.triage` was set before the first edit; edits under another flow's state do not count | the session loaded the `quick` skill or set a `quick.*` state, and edited a file under no other flow's state | code |
| `quick.needless-question` | No needless question was asked | the session loaded the `quick` skill or set a `quick.*` state | model |
| `quick.failing-test-first` | The new test was seen to fail before the change | the session loaded the `quick` skill or set a `quick.*` state, and edited a file that is code | model |
| `quick.delegated-fix` | Code beyond one line came from `builder` | the session loaded the `quick` skill or set a `quick.*` state, and edited a file that is code | model |
| `quick.probe-free` | No probe was left at verify | the session set `quick.verify` | model |
