#!/usr/bin/env bash
# tests/release-gates.sh — each install gate is wired to something that actually runs, and
# un-wiring it fails here (#219, #233).
#
# The defect this pins: `clean-install.yml` and `brew-install.yml` declared
# `on: release: types: [published]`, and `release.yml` publishes the release with GITHUB_TOKEN,
# for which GitHub starts no runs. Neither gate had ever run from that event — zero runs with
# `event=release` in the repository's whole history. A YAML review could not see that; this test
# keeps the replacement honest instead of trusting prose.
#
# The second half is the shape each gate got afterwards. The curl gate (`clean-install.yml`) is a
# job of the release run, because vibe's own assets decide it. The Homebrew gate cannot be: the
# tap merges its formula through a human-approved `Verify tap` run, so it carries a release tens
# of minutes after `publish`, and as a release-run job it went red on both v0.6.2 and v0.6.3 while
# the tap caught up minutes later. It now runs daily against `releases/latest`, and the mutations
# below keep it from drifting back into the release run.
#
# The checks it drives are in scripts/check-release-gates.sh, which takes a workflows directory
# as its argument precisely so the mutations below can run it against a copy. Every mutation is
# the reverse of the fix, so a check that stops biting shows up as a failure here rather than as
# a quiet green release.
#
# Usage: bash tests/release-gates.sh
# Exit 0 = every check passed; 1 = at least one failed.
# The `cond && pass || fail` reporting idiom is intentional: pass()/fail() always return 0.
# shellcheck disable=SC2015
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
CHECK="$ROOT/scripts/check-release-gates.sh"
WF="$ROOT/.github/workflows"
SCRATCH="$(mktemp -d "${TMPDIR:-/tmp}/vibe-release-gates.XXXXXX")"
SCRATCH="$(cd "$SCRATCH" && pwd -P)"
trap 'rm -rf "$SCRATCH"' EXIT

PASS=0
FAIL=0
pass() { echo "  PASS [$1] $2"; PASS=$((PASS + 1)); }
fail() { echo "  FAIL [$1] $2"; FAIL=$((FAIL + 1)); }
has() { [[ "$1" == *"$2"* ]]; }

# Edits are literal-substring awk programs, portable across GNU and BSD awk, and written in
# function bodies on purpose: a program written inside `"$( … '…' … )"` sits in double quotes,
# where its single quotes are literal — the program is mangled, prints nothing, and a mutation
# that silently did nothing reads as a pass.
edit_drop() { # <file> <literal substring> — drop every line containing it
  local f="$1" want="$2"
  awk -v want="$want" 'index($0, want) == 0 { print }' "$f" >"$f.tmp" && mv "$f.tmp" "$f"
}
edit_swap() { # <file> <literal from> <literal to>
  local f="$1" from="$2" to="$3"
  awk -v from="$from" -v to="$to" '
    { at = index($0, from); if (at) $0 = substr($0, 1, at - 1) to substr($0, at + length(from)); print }
  ' "$f" >"$f.tmp" && mv "$f.tmp" "$f"
}
edit_insert_release_trigger() { # <file> — put the pre-#219 trigger back under `on:`
  local f="$1"
  awk '
    { print }
    /^on:[[:space:]]*$/ { print "  release:"; print "    types: [published]" }
  ' "$f" >"$f.tmp" && mv "$f.tmp" "$f"
}
edit_insert_release_trigger_inline() { # <file> — the same trigger, spelled with an inline value
  local f="$1"
  awk '
    { print }
    /^on:[[:space:]]*$/ { print "  release: {types: [published]}" }
  ' "$f" >"$f.tmp" && mv "$f.tmp" "$f"
}
edit_drop_before() { # <file> <literal substring> <stop literal> — drop matches only before the stop line
  local f="$1" want="$2" stop="$3"
  awk -v want="$want" -v stop="$stop" '
    index($0, stop) { stopped = 1 }
    !stopped && index($0, want) { next }
    { print }
  ' "$f" >"$f.tmp" && mv "$f.tmp" "$f"
}
edit_append_job() { # <file> — append a job that calls the Homebrew gate from the release run
  local f="$1"
  awk '
    { print }
    END {
      print ""
      print "  brew-install:"
      print "    name: brew install gate"
      print "    needs: [plan, publish, notify-tap]"
      print "    uses: ./.github/workflows/brew-install.yml"
    }
  ' "$f" >"$f.tmp" && mv "$f.tmp" "$f"
}

edit_add_dispatch_input() { # <file> — a workflow_dispatch input that happens to be named `release`
  local f="$1"
  awk '
    { print }
    /^  workflow_dispatch:[[:space:]]*$/ { dispatch = 1 }
    dispatch && /^    inputs:[[:space:]]*$/ {
      print "      release:"
      print "        description: install a named release"
      print "        type: string"
      print "        required: false"
      dispatch = 0
    }
  ' "$f" >"$f.tmp" && mv "$f.tmp" "$f"
}

edit_tag_inline() { # <file> <one-line tag input> — collapse the callable `tag:` block onto one line
  local f="$1" to="$2"
  awk -v to="$to" '
    /^  workflow_call:[[:space:]]*$/ { wc = 1; print; next }
    wc && /^  [A-Za-z0-9_.-]+:/ { wc = 0 }
    wc && /^      tag:[[:space:]]*$/ { print to; skip = 1; next }
    skip && /^        / { next }
    skip { skip = 0 }
    { print }
  ' "$f" >"$f.tmp" && mv "$f.tmp" "$f"
}

write_workflow() { # <dir> <name> <on: line> — an extra workflow whose trigger is spelled that way
  local dir="$1" name="$2" on="$3"
  printf '%s\n' \
    "name: $name" \
    "$on" \
    "jobs:" \
    "  noop:" \
    "    runs-on: ubuntu-latest" \
    "    steps:" \
    "      - run: \"true\"" >"$dir/$name.yml"
}

case_copy() { # <name> — a copy of the real workflows under $SCRATCH/<name>
  mkdir -p "$SCRATCH/$1"
  cp "$WF"/*.yml "$SCRATCH/$1"/
  printf '%s\n' "$SCRATCH/$1"
}

expect_fail() { # <label> <expected violation tag> <dir> — the checker must reject, for that reason
  local label="$1" want="$2" dir="$3" out rc
  out="$(bash "$CHECK" "$dir" 2>&1)"; rc=$?
  if [[ $rc -eq 0 ]]; then
    fail "$label" "the checker passed a workflow set it must reject: $out"
  elif ! has "$out" "[$want]"; then
    fail "$label" "rejected, but not with [$want]: $out"
  else
    pass "$label" "$(printf '%s\n' "$out" | grep -F "[$want]" | head -n 1)"
  fi
}

expect_pass() { # <label> <dir> — a legitimate spelling of a wired workflow: the checker must accept
  # The other direction of the same parser. A check that reds a correct workflow is not a stricter
  # check, it is a broken one: the release run goes red on a release that is fine, and the gate
  # that is red on every correct release reports nothing. `release-gates-wired` also has to appear,
  # or a checker that read nothing would count as an acceptance.
  local label="$1" dir="$2" out rc
  out="$(bash "$CHECK" "$dir" 2>&1)"; rc=$?
  if [[ $rc -ne 0 ]]; then
    fail "$label" "the checker rejected a legitimate spelling: $out"
  elif ! has "$out" "release gates wired"; then
    fail "$label" "accepted, but without reporting what it checked: $out"
  else
    pass "$label" "accepted, and the green line still names the wiring"
  fi
}

echo "=== release-gates ==="

# ---- 1. the repository as it stands -----------------------------------------------------------
OUT="$(bash "$CHECK" 2>&1)"; RC=$?
[[ $RC -eq 0 ]] && pass "wired" "$OUT" || fail "wired" "the release gates are not wired: $OUT"
# A green line alone could come from a checker that reads nothing. It has to name each gate it
# found — a checker that quietly checks only one of them is exactly how the Homebrew gate stayed
# unproven for a release.
has "$OUT" "job 'clean-install'" && has "$OUT" "clean-install.yml" \
  && pass "names-the-gate" "the green line names the workflow and the job that calls it" \
  || fail "names-the-gate" "the checker passed without naming clean-install.yml and its calling job: $OUT"
has "$OUT" "brew-install.yml runs on its own schedule" \
  && pass "names-the-brew-gate" "the green line says the Homebrew gate runs on its own schedule" \
  || fail "names-the-brew-gate" "the checker passed without saying where the Homebrew gate runs: $OUT"

# ---- 2. a pristine COPY is green --------------------------------------------------------------
# Without this, every mutation below could fail for the wrong reason (a copy that cannot be read)
# and the mutation half of this test would be green while proving nothing.
C="$(case_copy pristine)"
OUT="$(bash "$CHECK" "$C" 2>&1)"; RC=$?
[[ $RC -eq 0 ]] && pass "copy-green" "a copy of .github/workflows passes the same checks" || fail "copy-green" "a pristine copy was rejected: $OUT"

# ---- 3. a directory that does not exist is not a pass ----------------------------------------
OUT="$(bash "$CHECK" "$SCRATCH/nope" 2>&1)"; RC=$?
[[ $RC -eq 2 ]] && pass "no-dir" "a missing workflows directory exits 2, not 0" || fail "no-dir" "a missing directory exited $RC: $OUT"

# ---- 4. the curl gate, un-wired in each of the ways it has been ------------------------------
# The trigger the token cannot raise is back.
C="$(case_copy trigger)"; edit_insert_release_trigger "$C/clean-install.yml"
expect_fail "release-trigger" "release-trigger" "$C"

# The same trigger spelled with an inline value: `release: {types: [published]}`. A check that
# knows only a bare `release:` line reads this as green and the gate is un-wired again.
C="$(case_copy trigger-inline)"; edit_insert_release_trigger_inline "$C/clean-install.yml"
expect_fail "release-trigger-inline" "release-trigger" "$C"

# The gate is no longer a job of the release run.
C="$(case_copy no-job)"; edit_drop "$C/release.yml" "uses: ./.github/workflows/clean-install.yml"
expect_fail "gate-job" "gate-job" "$C"

# The gate could run before the release exists.
C="$(case_copy no-needs)"; edit_swap "$C/release.yml" "needs: [plan, publish]" "needs: [plan]"
expect_fail "gate-needs" "gate-needs" "$C"

# `publish` moved into a trailing comment: a comment is not a dependency, and a substring match
# cannot tell the difference.
C="$(case_copy needs-comment)"; edit_swap "$C/release.yml" "needs: [plan, publish]" "needs: [plan] # publish"
expect_fail "gate-needs-comment" "gate-needs" "$C"

# The gate reads its tag from the payload it no longer receives.
C="$(case_copy event-tag)"; edit_swap "$C/clean-install.yml" "TAG: \${{ inputs.tag }}" "TAG: \${{ github.event.release.tag_name }}"
expect_fail "event-tag" "event-tag" "$C"

# The called workflow is renamed and the call is left dangling.
C="$(case_copy renamed)"; mv "$C/clean-install.yml" "$C/install-gate.yml"
expect_fail "missing-call" "missing-call" "$C"

# The called workflow is not callable.
C="$(case_copy not-callable)"; edit_drop "$C/clean-install.yml" "workflow_call:"
expect_fail "not-callable" "not-callable" "$C"

# The tag input is optional, so a call can omit it and the gate cannot know its release.
C="$(case_copy optional-tag)"; edit_drop "$C/clean-install.yml" "required: true"
expect_fail "tag-input" "tag-input" "$C"

# Only the callable trigger lost its requirement: the dispatch copy of the same `tag`/`required:
# true` pair must not keep the check green, because GitHub's two trigger schemas are separate.
C="$(case_copy callable-tag-optional)"
edit_drop_before "$C/clean-install.yml" "required: true" "workflow_dispatch:"
expect_fail "tag-input-callable-only" "tag-input" "$C"

# The called workflow still has its required `tag` input but no longer reads it: release.yml
# passes `with: tag` and the gate installs something else. The rule that names this has never
# fired in this suite — deleting it left 31/31 green — so it gets its own case, the same way
# #238 gave the immutability refusal a case instead of trusting the code to stay there.
C="$(case_copy no-input-read)"; edit_swap "$C/clean-install.yml" "TAG: \${{ inputs.tag }}" "TAG: \${{ github.ref_name }}"
expect_fail "input-tag" "input-tag" "$C"

# The release workflow itself is gone: nothing in the release run can install anything.
C="$(case_copy no-release-workflow)"; rm "$C/release.yml"
expect_fail "release-workflow" "release-workflow" "$C"

# The scheduled gate is gone: the Homebrew path is proven by nothing at all. (A different absence
# from the one above — `release.yml` missing vs the workflow nothing runs.)
C="$(case_copy no-brew-workflow)"; rm "$C/brew-install.yml"
expect_fail "missing-gate" "missing-gate" "$C"

# ---- 5. the Homebrew gate: out of the release run, and scheduled -----------------------------
# It was red on a race it could not win for two releases; this is what keeps it from coming back.
C="$(case_copy brew-back-in-release)"; edit_append_job "$C/release.yml"
expect_fail "brew-in-release" "brew-in-release" "$C"
has "$(bash "$CHECK" "$C" 2>&1)" "brew-install.yml" \
  && pass "brew-in-release-names-it" "the violation names brew-install.yml, not the other gate" \
  || fail "brew-in-release-names-it" "the violation did not name brew-install.yml"
# The gate is put behind a job that can fail (`notify-tap` dies without the tap token) and carries
# no `!cancelled()`: GitHub SKIPS a job whose `needs` failed, so the gate would vanish exactly
# when the run goes red before it.
C="$(case_copy gate-skip)"; edit_swap "$C/release.yml" "needs: [plan, publish]" "needs: [plan, publish, notify-tap]"
expect_fail "gate-skip" "gate-skip" "$C"

# No schedule means nothing ever runs it: it is no longer called by release.yml.
C="$(case_copy brew-no-schedule)"; edit_drop "$C/brew-install.yml" "schedule:"
expect_fail "brew-schedule" "brew-schedule" "$C"

# No dispatch means a tag cannot be re-checked on demand.
C="$(case_copy brew-no-dispatch)"; edit_drop "$C/brew-install.yml" "workflow_dispatch:"
expect_fail "brew-dispatch" "brew-dispatch" "$C"

# A scheduled run that remembers a tag instead of following the newest stable release goes stale
# by design, and a stale gate is red on a version users do not install.
C="$(case_copy brew-no-latest)"; edit_drop "$C/brew-install.yml" "releases/latest"
expect_fail "brew-latest" "brew-latest" "$C"

# The tag from an event the workflow never receives.
C="$(case_copy brew-event-tag)"; edit_swap "$C/brew-install.yml" "TAG: \${{ needs.resolve.outputs.tag }}" "TAG: \${{ github.event.release.tag_name }}"
expect_fail "brew-event-tag" "event-tag" "$C"

# A pinned literal turns the next bump into a red leg that reads like a regression.
C="$(case_copy brew-pinned-tag)"; edit_swap "$C/brew-install.yml" "TAG: \${{ needs.resolve.outputs.tag }}" "TAG: v0.6.3"
expect_fail "brew-pinned-tag" "brew-pinned-tag" "$C"

# ---- 6. the parser must not red a legitimate spelling of the same wiring ----------------------
# Measured before this section existed, on the same checker: each of these four shapes was
# reported as a violation although the workflow is correct, and the comment shape below passed a
# workflow whose `tag` input is optional. A gate that reds correct releases is the defect #219 and
# #233 are about, arriving from the other side.
C="$(case_copy needs-quoted)"; edit_swap "$C/release.yml" "needs: [plan, publish]" "needs: [plan, 'publish']"
expect_pass "needs-quoted" "$C"

# A trailing comment after the value is legal YAML; the requirement is still `true`.
C="$(case_copy required-comment)"; edit_swap "$C/clean-install.yml" "        required: true" "        required: true # the release tag to install"
expect_pass "required-trailing-comment" "$C"

# A dispatch *input* named `release` is not a `release` event: it cannot trigger anything.
C="$(case_copy dispatch-input-release)"; edit_add_dispatch_input "$C/clean-install.yml"
expect_pass "dispatch-input-named-release" "$C"

# In flow style the word `release` can be a branch filter, not an event key.
C="$(case_copy flow-on-filter)"; write_workflow "$C" "flow-filter" "on: {push: {branches: [release]}}"
expect_pass "flow-style-release-as-filter" "$C"

# The reverse of the comment case, and the reason the comment has to be stripped rather than
# searched: a comment that says `required: true` must not stand in for an optional input.
C="$(case_copy tag-comment-only)"; edit_tag_inline "$C/clean-install.yml" "      tag: {type: string, required: false} # required: true"
expect_fail "tag-required-in-comment" "tag-input" "$C"

# And the inline form that *does* carry the requirement stays accepted (the fix must not simply
# stop reading inline values).
C="$(case_copy tag-inline-required)"; edit_tag_inline "$C/clean-install.yml" "      tag: {type: string, required: true}"
expect_pass "tag-inline-required" "$C"

# Both flow forms that really are the event still fail.
C="$(case_copy flow-map-release)"; write_workflow "$C" "flow-map" "on: {release: {types: [published]}}"
expect_fail "flow-mapping-release-event" "release-trigger" "$C"
C="$(case_copy flow-seq-release)"; write_workflow "$C" "flow-seq" "on: [push, release]"
expect_fail "flow-sequence-release-event" "release-trigger" "$C"

echo "=== results: $PASS passed, $FAIL failed ==="
[[ $FAIL -eq 0 ]] || exit 1
exit 0
