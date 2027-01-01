---
type: lessons
description: Shell scripts, CI jobs and release publishing.
applies: [scripts, tests/*.sh, install.sh, .github, packaging, Taskfile.yml]
updated: 2027-01-01
---

### Keep early-exit readers out of `pipefail` pipelines
**Pattern:** `grep -q` closed the pipe early, the producer got SIGPIPE, and CI reported a false failure.
**Rule:** Feed early-exit consumers by redirection or process substitution. Give any command that may read stdin inside a `while read` loop `</dev/null`; a headless CLI eats the loop's input.
**Tags:** bash, ci
**Date:** 2026-11-20

### Shell scripts must hold on stock macOS bash and the CI shellcheck
**Pattern:** Empty arrays broke bash 3.2, a newer local shellcheck missed a CI finding, and zsh read `$branch:` as a modifier.
**Rule:** Expand arrays as `${arr[@]+"${arr[@]}"}`, never write `A && B || C`, and brace a variable before a colon and quote the refspec (`"${branch}:..."`). Trust the CI shellcheck over the local one.
**Tags:** bash, ci, git
**Date:** 2026-12-02

### Read the failed CI job's raw log first
**Pattern:** Summaries, a 502 page and a swallowed checker message hid the real cause.
**Rule:** Fetch the exact job log (`gh api --allow-escape-sequences repos/<o>/<r>/actions/jobs/<id>/logs`). Make each suite print the output of a check that fails unexpectedly. Call an unreproduced cause unresolved.
**Tags:** ci, verification
**Date:** 2026-11-02

### Split a CI job by measured time
**Pattern:** A split by directory would have kept 89% of the time in one leg.
**Rule:** Read the step times from the job log before you cut. A shard must reject an unknown suite name and say that it is a subset.
**Tags:** ci, performance
**Date:** 2026-12-06

### Let the receiver publish across repositories
**Pattern:** Direct pushes to the Homebrew tap failed its rules; merges by `GITHUB_TOKEN` start no workflow, and a concurrency group drops waiting runs.
**Rule:** Senders only notify, and fail when that fails. The receiver rebuilds from the latest releases and handles untrusted input without a token.
**Tags:** release, ci
**Date:** 2026-12-12
