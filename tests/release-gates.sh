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

# The gate is no longer a job of the release run.
C="$(case_copy no-job)"; edit_drop "$C/release.yml" "uses: ./.github/workflows/clean-install.yml"
expect_fail "gate-job" "gate-job" "$C"

# The gate could run before the release exists.
C="$(case_copy no-needs)"; edit_swap "$C/release.yml" "needs: [plan, publish]" "needs: [plan]"
expect_fail "gate-needs" "gate-needs" "$C"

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

# ---- 5. the Homebrew gate: out of the release run, and scheduled -----------------------------
# It was red on a race it could not win for two releases; this is what keeps it from coming back.
C="$(case_copy brew-back-in-release)"; edit_append_job "$C/release.yml"
expect_fail "brew-in-release" "brew-in-release" "$C"
has "$(bash "$CHECK" "$C" 2>&1)" "brew-install.yml" \
  && pass "brew-in-release-names-it" "the violation names brew-install.yml, not the other gate" \
  || fail "brew-in-release-names-it" "the violation did not name brew-install.yml"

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

echo "=== results: $PASS passed, $FAIL failed ==="
[[ $FAIL -eq 0 ]] || exit 1
exit 0
