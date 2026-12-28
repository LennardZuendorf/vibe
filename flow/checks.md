# Checks

`vibe reflect` and evals judge a session with these rows.

| ID | Check | Applies when | By |
|---|---|---|---|
| `flow.superpowers` | Superpowers skills were used to design, to plan and to build test-first | the work designed, planned or built a feature | code |
| `flow.agent-model` | Every subagent call named a model | the work started a subagent | code |
| `flow.literal-approval` | Each gate was crossed on a literal approval from the user | the work crossed a gate | model |
| `flow.right-work` | The subagents were given the right work | the work started a subagent | model |
