# Doctor flags the retired skill name: design

**Goal:** `vibe doctor` tells you when the shared store's `AGENTS.md` still names the skill `vibe-root`, which is now `vibe`.

## Context

- Serves: [D48](../../spec/decisions/d48-global-store-and-projection.md) (every host reads this file) and the open point in [adherence follow-ups](../../spec/questions/adherence-follow-ups.md).
- Constrained by: [D58](../../spec/decisions/d58-present-everywhere.md) (text outside the `vibe:house` region is the user's, so doctor reports and never edits).

## Behaviour

- One finding, `retired-skill-name`, severity warning, with no host. It is given once, whatever the number of hosts.
- It fires when `paths.store_agents()` contains `vibe-root` as a whole word: no letter, digit, `-` or `_` directly before or after it.
- The message names the file and the line of the first match, and says to write `vibe` instead. More matches add no more warnings.
- A missing or unreadable file gives nothing. Doctor never edits the file, and a warning does not change the exit code.

## Choices

- **In `check()`, after the host loop.** `store_checks` runs per host and would repeat the warning. Like every finding of `check()`, it needs at least one host to look at.
- **Text match, no Markdown parsing.** A path such as `skills/vibe-root/SKILL.md` counts too: it is also out of date.

## Shape changes

- `questions/adherence-follow-ups.md` — drop the line about the retired name.
- `tech/cli/cli-store.md` — `vibe doctor` reports `retired-skill-name`.
