#!/usr/bin/env bash
# tests/ci-retry.sh — the "retry unstarted jobs" workflow, executed.
#
# Why this exists: GitHub's macOS arm64 pool sometimes never starts a job — the annotation reads
# "The job was not acquired by Runner of type hosted even after multiple attempts", the job is
# cancelled with zero steps, and the run goes red without a single test having executed. That is
# the condition that made `main` look broken when it was only unlucky, and it is how an 18k-line
# PR ends up "green" on attention alone. `retry.yml` re-runs failed jobs once, but only when every
# failed job was never started.
#
# A retry rule that cannot tell capacity from a defect is worse than none: it becomes a machine
# that hides real failures. So this suite does not grep for the phrase — it extracts retry.yml's
# real `run:` body and executes it against a stub `gh`, then reads back what the step asked the
# API to do.
#
# What it pins:
#   - all failed jobs carry "not acquired by Runner": rerun-failed-jobs is POSTed exactly once;
#   - ONE job that ran and exited non-zero: no rerun at all (the run stays red, as it must);
#   - a cancelled job with no annotation at all (cancelled by a newer push): no rerun;
#   - nothing failed or cancelled: no rerun, and the step says so;
#   - a SECOND capacity miss on a retry is retried again (PR #257: one shot left a PR red on a
#     leg that never ran), while a real failure anywhere in the attempt history stops every
#     later retry, and past MAX_ATTEMPTS the refusal is written to the log;
#   - the annotation check is load-bearing: with it deleted, the "real failure" case above goes
#     red. That mutation is the whole point — without it this suite would pin a stub, not a rule;
#   - the trigger is the `ci` and `release` workflows on completion, the budget is declared, and
#     `actions: write` is granted.
#
# Usage: bash tests/ci-retry.sh
# Exit 0 = every case passed; 1 = at least one failed.
# Bash 3.2 safe (the macOS leg runs this): no associative arrays, no mapfile.
# shellcheck disable=SC2015,SC2016
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
WF="$ROOT/.github/workflows/retry.yml"
STEP="Re-run when only unstarted jobs failed"

PASS=0
FAIL=0
pass() { echo "  PASS [$1] $2"; PASS=$((PASS + 1)); }
fail() { echo "  FAIL [$1] $2"; FAIL=$((FAIL + 1)); }
has() { [[ "$1" == *"$2"* ]]; }

echo "=== ci-retry ==="

[[ -f "$WF" ]] || { fail "present" "missing .github/workflows/retry.yml"; echo "=== results: $PASS passed, $FAIL failed ==="; exit 1; }

WORK="$(mktemp -d "${TMPDIR:-/tmp}/vibe-ci-retry.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

extract_body() { # $1 = workflow file, $2 = output path
  awk -v want="$STEP" '
    /^      - name: / {
      if (inrun) exit
      if ($0 == "      - name: " want) instep = 1
      next
    }
    instep && /^        run: \|$/ { inrun = 1; next }
    inrun {
      if ($0 ~ /^          /) { sub(/^          /, ""); print; next }
      exit
    }
  ' "$1" >"$2"
}

BODY="$WORK/step.sh"
extract_body "$WF" "$BODY"
if [[ -s "$BODY" ]]; then
  pass "extract" "read the '$STEP' step body ($(wc -l <"$BODY" | tr -d ' ') lines) out of retry.yml"
else
  fail "extract" "could not find a '$STEP' step with a run block — the suite would prove nothing"
  echo "=== results: $PASS passed, $FAIL failed ==="
  exit 1
fi

# A stub `gh`: answers the two endpoints the step reads and logs every call in order, so a case can
# assert what was *asked of the API*, not just the exit code.
#   $FIXTURE/jobs.tsv      — id<TAB>name<TAB>conclusion, attempt 1
#   $FIXTURE/jobs-<n>.tsv  — the same for attempt n when an attempt's history matters
#   $FIXTURE/ann-<id>      — the annotation messages for that check-run, one per line
STUB="$WORK/bin"
mkdir -p "$STUB"
cat >"$STUB/gh" <<'STUB_GH'
#!/usr/bin/env bash
# Stub gh: logs every call, then answers the three endpoints the step reads. The endpoint is the
# first argument that looks like one — `gh api` takes flags (`-X POST`) before it, so the position
# varies and matching on $2 alone silently answers nothing (which is how a stub becomes a lie).
set -u
printf '%s\n' "$*" >>"$FIXTURE/calls.log"
endpoint=""
for a in "$@"; do
  case "$a" in repos/*) endpoint="$a"; break;; esac
done
case "$endpoint" in
  */jobs\?per_page=100)
    # attempts/<n>/jobs — serve that attempt's fixture when one exists, else the attempt-1 one.
    n="$(printf '%s' "$endpoint" | sed -E 's#.*/attempts/([0-9]+)/jobs.*#\1#')"
    fixture="$FIXTURE/jobs.tsv"
    [[ -f "$FIXTURE/jobs-$n.tsv" ]] && fixture="$FIXTURE/jobs-$n.tsv"
    if [[ -f "$fixture" ]]; then
      while IFS="$(printf '\t')" read -r id name concl; do
        [[ -z "$id" ]] && continue
        if [[ "$concl" == "failure" || "$concl" == "cancelled" ]]; then
          printf '%s\t%s\n' "$id" "$name"
        fi
      done <"$fixture"
    fi
    ;;
  */check-runs/*/annotations)
    id="$(printf '%s' "$endpoint" | sed -E 's#.*/check-runs/([0-9]+)/annotations#\1#')"
    [[ -f "$FIXTURE/ann-$id" ]] && cat "$FIXTURE/ann-$id"
    ;;
  */rerun-failed-jobs)
    echo "rerun-requested" >>"$FIXTURE/calls.log"
    ;;
esac
exit 0
STUB_GH
chmod +x "$STUB/gh"

# Runs the extracted body with the stub in front of PATH and the given fixture. Echoes the rc.
run_case() { # $1 = case dir, $2 = run_attempt (default 1)
  FIXTURE="$1" PATH="$STUB:$PATH" RUNNER_TEMP="$1" GITHUB_REPOSITORY="o/r" RUN_ID="42" \
    RUN_ATTEMPT="${2:-1}" MAX_ATTEMPTS="3" \
    bash "$BODY" >"$1/stdout" 2>&1
  echo "$?"
}

new_case() { # $1 = name -> echoes the dir
  d="$WORK/$1"
  mkdir -p "$d"
  printf '' >"$d/calls.log"
  echo "$d"
}

reruns() { grep -c '^rerun-requested$' "$1/calls.log" 2>/dev/null || true; }

# --- case 1: capacity only -> retried exactly once
c="$(new_case capacity)"
printf '11\trust (macos)\tfailure\n12\tsuites (rest)\tsuccess\n' >"$c/jobs.tsv"
printf 'The job was not acquired by Runner of type hosted even after multiple attempts.\n' >"$c/ann-11"
rc="$(run_case "$c")"
if [[ "$rc" == "0" ]] && [[ "$(reruns "$c")" == "1" ]]; then
  pass "capacity" "an unstarted job is re-run once"
else
  fail "capacity" "expected rc 0 and one rerun; rc=$rc reruns=$(reruns "$c")"
fi

# --- case 2: a real failure alongside capacity -> nothing is retried
c="$(new_case real)"
printf '11\trust (macos)\tfailure\n12\tlint\tsuccess\n' >"$c/jobs.tsv"
printf 'error: could not compile `vibe`\n' >"$c/ann-11"
rc="$(run_case "$c")"
if [[ "$rc" == "0" ]] && [[ "$(reruns "$c")" == "0" ]] && has "$(cat "$c/stdout")" "real failure"; then
  pass "real-failure" "a job that ran and failed is never retried"
else
  fail "real-failure" "expected rc 0, zero reruns and a named refusal; rc=$rc reruns=$(reruns "$c")"
fi

# --- case 3: mixed, one unstarted one real -> still nothing retried
c="$(new_case mixed)"
printf '11\trust (macos)\tfailure\n12\tsuites (flow)\tfailure\n' >"$c/jobs.tsv"
printf 'The job was not acquired by Runner of type hosted even after multiple attempts.\n' >"$c/ann-11"
printf 'assertion failed: left == right\n' >"$c/ann-12"
rc="$(run_case "$c")"
if [[ "$rc" == "0" ]] && [[ "$(reruns "$c")" == "0" ]]; then
  pass "mixed" "one real failure blocks the retry even when another job was mere capacity"
else
  fail "mixed" "expected no rerun; rc=$rc reruns=$(reruns "$c")"
fi

# --- case 4: a cancelled job with no annotation (superseded by a newer push) -> not retried
c="$(new_case unannotated)"
printf '11\tsuites (rest)\tcancelled\n' >"$c/jobs.tsv"
: >"$c/ann-11"
rc="$(run_case "$c")"
if [[ "$rc" == "0" ]] && [[ "$(reruns "$c")" == "0" ]]; then
  pass "unannotated" "a cancellation with no capacity annotation is not a retry reason"
else
  fail "unannotated" "expected no rerun; rc=$rc reruns=$(reruns "$c")"
fi

# --- case 5: nothing failed -> quiet exit
c="$(new_case none)"
printf '11\tlint\tsuccess\n' >"$c/jobs.tsv"
rc="$(run_case "$c")"
if [[ "$rc" == "0" ]] && [[ "$(reruns "$c")" == "0" ]] && has "$(cat "$c/stdout")" "nothing to retry"; then
  pass "nothing" "a run with no failed job retries nothing"
else
  fail "nothing" "expected a quiet exit; rc=$rc reruns=$(reruns "$c")"
fi

# --- case 6: a SECOND capacity miss (PR #257) -> retried again, within the bound.
# Attempt 1 missed capacity, was retried, and attempt 2 missed as well. One shot left the PR
# red on a leg that never ran a step; the second miss is the same fact as the first.
c="$(new_case second-miss)"
printf '11\trust (macos)\tfailure\n' >"$c/jobs-1.tsv"
printf '12\trust (macos)\tfailure\n' >"$c/jobs-2.tsv"
printf 'The job was not acquired by Runner of type hosted even after multiple attempts.\n' >"$c/ann-11"
printf 'The job was not acquired by Runner of type hosted even after multiple attempts.\n' >"$c/ann-12"
rc="$(run_case "$c" 2)"
if [[ "$rc" == "0" ]] && [[ "$(reruns "$c")" == "1" ]]; then
  pass "second-miss" "a retry that also missed capacity is retried again"
else
  fail "second-miss" "expected rc 0 and one rerun on attempt 2; rc=$rc reruns=$(reruns "$c")"
fi

# --- case 7: the HISTORY carries a real failure -> a later capacity miss does not launder it.
c="$(new_case history-real)"
printf '11\trust (macos)\tfailure\n' >"$c/jobs-1.tsv"
printf 'error: could not compile `vibe`\n' >"$c/ann-11"
printf '12\trust (macos)\tfailure\n' >"$c/jobs-2.tsv"
printf 'The job was not acquired by Runner of type hosted even after multiple attempts.\n' >"$c/ann-12"
rc="$(run_case "$c" 2)"
if [[ "$rc" == "0" ]] && [[ "$(reruns "$c")" == "0" ]] &&
  has "$(cat "$c/stdout")" "real failure"; then
  pass "history-real" "a real failure on an earlier attempt stops every later retry"
else
  fail "history-real" "expected no rerun and a named refusal; rc=$rc reruns=$(reruns "$c")"
fi

# --- case 8: out of budget -> red is left red, and the log says why.
c="$(new_case bound)"
printf '11\trust (macos)\tfailure\n' >"$c/jobs-1.tsv"
printf '12\trust (macos)\tfailure\n' >"$c/jobs-2.tsv"
printf '13\trust (macos)\tfailure\n' >"$c/jobs-3.tsv"
printf 'The job was not acquired by Runner of type hosted even after multiple attempts.\n' >"$c/ann-13"
rc="$(run_case "$c" 3)"
if [[ "$rc" == "0" ]] && [[ "$(reruns "$c")" == "0" ]] &&
  has "$(cat "$c/stdout")" "leaving the run red for a human"; then
  pass "bound" "past MAX_ATTEMPTS nothing is retried and the refusal is logged"
else
  fail "bound" "expected a logged refusal and no rerun; rc=$rc reruns=$(reruns "$c")"
fi

# --- case 9 (mutation): make the annotation check always pass -> case 2 must go red.
# This is what makes the suite a test of the rule rather than of the stub. (Deleting the line
# outright would leave `then`/`else` dangling and fail to parse, which proves nothing.)
MUT="$WORK/mutant.sh"
sed "s|if grep -q 'not acquired by Runner' <<< \"\$messages\"; then|if true; then|" "$BODY" >"$MUT"
if cmp -s "$BODY" "$MUT"; then
  fail "mutation" "could not neuter the annotation check — its condition is no longer in the step"
else
  c="$(new_case mutant)"
  printf '11\trust (macos)\tfailure\n' >"$c/jobs.tsv"
  printf 'error: could not compile `vibe`\n' >"$c/ann-11"
  FIXTURE="$c" PATH="$STUB:$PATH" RUNNER_TEMP="$c" GITHUB_REPOSITORY="o/r" RUN_ID="42" \
    RUN_ATTEMPT="1" MAX_ATTEMPTS="3" \
    bash "$MUT" >"$c/stdout" 2>&1
  if [[ "$(reruns "$c")" == "1" ]]; then
    pass "mutation" "with the check neutered a real failure IS retried — so the check is load-bearing"
  else
    fail "mutation" "neutering the annotation check changed nothing; the check may be dead code"
  fi
fi

# --- declaration checks: the workflow must be wired to the events it claims.
decl() { grep -qE "$2" "$WF" && pass "$1" "$3" || fail "$1" "$3"; }
decl "trigger" '^    workflows: \[ci, release\]$' "retry.yml runs on completion of the ci AND release workflows"
decl "bound" "^      MAX_ATTEMPTS: '3'$" "the retry budget is declared"
decl "no-job-if-attempt" '^    if: github\.event\.workflow_run\.conclusion == .failure.$' \
  "the attempt budget is judged in the step, where a refusal is logged, not silently skipped"
decl "perm" '^  actions: write$' "it may re-run a run (actions: write)"
decl "perm-checks" '^  checks: read$' "it may read annotations (checks: read)"

echo "=== results: $PASS passed, $FAIL failed ==="
[[ "$FAIL" -eq 0 ]] || exit 1
