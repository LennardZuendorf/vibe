---
description: Transition the vibe flow state machine to a new state
---

Transition the vibe flow: $ARGUMENTS

For inspection or recovery, use `vibe flow status` and `vibe flow orders`.
Follow the resolved workflow's approval rules. For a requested move run
`vibe flow state set <target> [feature] [--confirm]`. Only translate an explicit
human confirm token into `--confirm`. Relay refusals and return successful moves
to Vibe for routing. Never edit the cursor by hand.
