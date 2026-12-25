#!/usr/bin/env bash
# The `ci` job is the one check a ruleset requires: it must refuse every verdict where a job
# it picked did not pass, and accept only skips the change rules asked for. Its jq program
# lives inline in ci.yml, so until now nothing had ever run it against a red verdict — a
# permissive edit (a dropped `passed(...)` clause, or a new job added to `needs:` and judged
# nowhere) would land green. Extract the step's own `run:` block and hand it fixture `needs`.
#
# usage: bash tests/ci-verdict-gate.sh
#        CI_VERDICT_WORKFLOW=<copy of ci.yml> bash tests/ci-verdict-gate.sh   (mutation proof)
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
WORKFLOW="${CI_VERDICT_WORKFLOW:-$ROOT/.github/workflows/ci.yml}"

block=$(mktemp)
needs_list=$(mktemp)
trap 'rm -f "$block" "$needs_list"' EXIT

# The gate: the `run:` block of the one step inside the `ci` job, dedented.
awk '
  $0 == "  ci:" { job = 1; next }
  job && /^  [a-z]/ { job = 0 }
  job && /^        run: \|$/ { capture = 1; next }
  capture {
    if ($0 != "" && $0 !~ /^          /) exit
    sub(/^          /, "")
    print
  }
' "$WORKFLOW" >"$block"

# What the gate is responsible for: the job list in `needs:`.
awk '
  $0 == "  ci:" { job = 1; next }
  job && /^  [a-z]/ { job = 0 }
  job && /^    needs: \[/ { gsub(/.*\[|\].*/, ""); gsub(/,/, " "); print; exit }
' "$WORKFLOW" >"$needs_list"

if [ ! -s "$block" ] || ! grep -q 'jq -e' "$block"; then
  echo "FAIL could not extract the verdict gate from $WORKFLOW" >&2
  exit 1
fi
if [ ! -s "$needs_list" ]; then
  echo "FAIL could not extract the job list of the verdict gate from $WORKFLOW" >&2
  exit 1
fi

# A verdict with every check picked and green; each case makes one thing go wrong.
base='{"changes":{"result":"success","outputs":{"spec":"true","lint":"true","test":"true","docs":"true","macos":"true","e2e":"true"}},"spec":{"result":"success","outputs":{}},"lint":{"result":"success","outputs":{}},"test":{"result":"success","outputs":{}},"test-macos":{"result":"success","outputs":{}},"e2e":{"result":"success","outputs":{}}}'

failed=0
checked=0
refused=0
expected() { # expected <name> <0|1> [jq args...] <jq filter over the verdict>
  local name=$1 want=$2 verdict rc=0
  shift 2
  verdict=$(jq -c "$@" <<<"$base") || { echo "FAIL $name: the fixture is not valid JSON"; failed=$((failed + 1)); return; }
  NEEDS="$verdict" bash "$block" >/dev/null 2>&1 || rc=$?
  checked=$((checked + 1))
  [ "$rc" -ne 0 ] && refused=$((refused + 1))
  if [ "$want" -eq 0 ] && [ "$rc" -ne 0 ]; then
    echo "FAIL $name: the gate refused a verdict it must accept (rc=$rc)"
    failed=$((failed + 1))
  elif [ "$want" -ne 0 ] && [ "$rc" -eq 0 ]; then
    echo "FAIL $name: the gate accepted a verdict it must refuse"
    failed=$((failed + 1))
  fi
}

expected "every picked job green" 0 '.'
expected "the change rules failed" 1 '.changes.result="failure"'
expected "the change rules were cancelled" 1 '.changes.result="cancelled"'
expected "spec failed" 1 '.spec.result="failure"'
expected "lint failed" 1 '.lint.result="failure"'
expected "test failed" 1 '.test.result="failure"'
expected "macOS failed" 1 '.["test-macos"].result="failure"'
expected "e2e failed" 1 '.e2e.result="failure"'
# A cancelled job is not a skip: the checks never ran, which is not the same as asked for.
expected "a cancelled job is not a skip" 1 '.spec.result="cancelled"'
expected "spec skipped though picked" 1 '.spec.result="skipped"'
expected "spec skipped, not picked" 0 '.spec.result="skipped" | .changes.outputs.spec="false"'
expected "lint skipped though picked" 1 '.lint.result="skipped"'
expected "test skipped though test picked" 1 '.test.result="skipped" | .changes.outputs.docs="false"'
expected "test skipped and nothing picked it" 0 '.test.result="skipped" | .changes.outputs.test="false" | .changes.outputs.docs="false"'
expected "macOS skipped though picked" 1 '.["test-macos"].result="skipped"'
expected "macOS skipped, not picked" 0 '.["test-macos"].result="skipped" | .changes.outputs.macos="false"'
expected "e2e skipped though picked" 1 '.e2e.result="skipped"'

# Every job the gate waits for is judged by its own failure. A job added to `needs:` and
# judged nowhere is the one hole that reads green: the gate would accept its red.
read -ra jobs <<<"$(cat "$needs_list")"
for job in "${jobs[@]}"; do
  # shellcheck disable=SC2016  # the jq program expands $j, not the shell.
  expected "a failing $job is refused" 1 --arg j "$job" '.[$j].result="failure"'
done

[ "$failed" -eq 0 ] || exit 1
echo "ci-verdict-gate: $checked cases hold ($refused of them refused, as they must)"
