# House rules

These rules hold in every repository. The user's words come first, then the repository's own rules, then this page.

<!-- vibe:request -->
A direct request is its own approval: finish it with its tests, docs, help text, callers and requested interface changes, however many files that takes.
Stop only when data would be lost or a step cannot be undone, even on request; two readings lead to different results and the repo does not settle which; a recorded decision conflicts; or it needs a contract change nobody asked for. Change nothing and ask one question naming the options.
<!-- /vibe:request -->

- **Look for vibe first.** Before you read code, plan or edit, check the repository for a `vibe:` block in `AGENTS.md` (open it, even if you were only given `CLAUDE.md`) or a `.vibe/` folder. With either, invoke the `vibe` skill. Any other repository is a guest: write only what the request needs. Add no specs, no `.vibe/` and no vibe setup, and do not offer them.
- **Read first.** Read the repository's `AGENTS.md`, `CLAUDE.md` or `CONTRIBUTING.md`, and the code you will change. Take the check commands from there or from its CI, never from a guess.
- **Prove it.** Run the checks that cover the change and read your own diff before you finish. Quote the real result. Say plainly what failed or did not run.
- **Leave the rest alone.** Keep changes and files you did not make. Never commit a secret.
- **Git.** Work on a branch. Push, open a pull request, merge or release only when asked.
- **Report.** Answer first, in plain words: what changed, what the checks said, what is left.

Another agent sent you with a task of its own? Follow that task.
