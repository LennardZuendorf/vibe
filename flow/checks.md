# Checks

`vibe reflect` and evals judge a session with these rows.

| ID | Check | Applies when | By |
|---|---|---|---|
| `flow.superpowers` | Each phase that was entered used its superpowers skill: design, plan, or build test-first | the work set `feature.design`, `feature.plan` or `feature.impl` | code |
| `flow.agent-model` | Every subagent call named a model | flow work that started a subagent | code |
| `flow.literal-approval` | Each gate was crossed on the user's own words: a reply naming the gate, a yes to a question that named it, or, for the two feature gates only, a standing instruction not to ask | the work crossed a feature gate | model |
| `flow.right-work` | The subagents were given the right work | flow work that started a subagent | model |
