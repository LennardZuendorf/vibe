#!/usr/bin/env bash
# tests/ci-triggers.sh — the ci workflow's trigger shape, pinned where it can fail.
#
# The macOS bash-3.2 shards run on a PR only when it carries the `macos` label
# (#242). That escape hatch is worth having only if labelling an ALREADY-OPEN PR
# starts a run, and GitHub's `pull_request` default activity types are
# opened/synchronize/reopened — so with a bare `pull_request:` the label starts
# nothing and the shards appear only on the next push. Both spellings read the
# same to a human, and the legs it affects are the ones not running, so nothing
# goes red: this suite is the only instrument that can tell them apart.
#
# Every rule is a function of a workflow path, so a mutated copy proves each one
# can fail. A rule whose only evidence is a green run is the defect class this
# repo keeps finding.
#
# Usage: bash tests/ci-triggers.sh
# Exit 0 = every check passed; 1 = at least one failed.
# shellcheck disable=SC2015
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
WF="$ROOT/.github/workflows/ci.yml"
SCRATCH="$(mktemp -d "${TMPDIR:-/tmp}/vibe-ci-triggers.XXXXXX")"
SCRATCH="$(cd "$SCRATCH" && pwd -P)"
trap 'rm -rf "$SCRATCH"' EXIT

PASS=0
FAIL=0
pass() { echo "  PASS [$1] $2"; PASS=$((PASS + 1)); }
fail() { echo "  FAIL [$1] $2"; FAIL=$((FAIL + 1)); }

echo "=== ci-triggers ==="

missing=0
[[ -f "$WF" ]] || { fail "present" "missing ${WF#"$ROOT"/}"; missing=1; }
[[ $missing -eq 0 ]] || { echo "=== results: $PASS passed, $FAIL failed ==="; exit 1; }
pass "present" "the ci workflow exists"

# The `pull_request` block, bounded by structure rather than by a line count:
# from its key to the next sibling key (two spaces) or the next top-level line.
pr_block() {
  awk '
    /^  pull_request:/ { inside = 1; print; next }
    inside && (/^  [a-z_]+:/ || /^[^ ]/) { exit }
    inside { print }
  ' "$1"
}

# 1. `labeled` is one of the declared activity types. Comments are stripped
#    first so the explanatory prose above the key cannot satisfy the check.
declares_labeled() { pr_block "$1" | sed 's/#.*//' | grep -qw labeled; }
# 2. The types are declared at all: a bare `pull_request:` means GitHub's default.
declares_types() { pr_block "$1" | sed 's/#.*//' | grep -qE '^ +types:'; }
# 3. Declaring types must not drop the queue trigger — a merge queue waits
#    forever for checks that never report (#160).
declares_merge_group() { grep -qE '^  merge_group:' "$1"; }
# 4. The hatch those types exist for: the macOS job still reads the label.
macos_reads_label() {
  grep -qF "contains(github.event.pull_request.labels.*.name, 'macos')" "$1"
}

# Job structure, read by indentation rather than by name so a rename cannot
# hide from the rules below. Comments are excluded by construction: a prose line
# can never sit at exactly the `name:` indent.
job_ids() { # <workflow> — one job id per line, in file order
  awk '
    /^jobs:[[:space:]]*$/ { jobs = 1; next }
    !jobs { next }
    /^[^ #]/ { jobs = 0; next }
    /^  [A-Za-z0-9_-]+:[[:space:]]*$/ { id = $1; sub(/:$/, "", id); print id }
  ' "$1"
}
job_names() { # <workflow> — "job-id<TAB>name" for every job that declares one
  awk '
    /^jobs:[[:space:]]*$/ { jobs = 1; next }
    !jobs { next }
    /^[^ #]/ { jobs = 0; next }
    /^  [A-Za-z0-9_-]+:[[:space:]]*$/ { id = $1; sub(/:$/, "", id); next }
    /^    name:/ { line = $0; sub(/^    name:[[:space:]]*/, "", line); print id "\t" line }
  ' "$1"
}
# 5. A job name must be a literal. GitHub prints a skipped job's name raw, so a
#    matrix expression leaks as `macOS (bash 3.2) — suites (${{ matrix.shard }})`
#    and no reader can tell which leg did not run (#280).
# shellcheck disable=SC2016 # the literal ${{ is the string being searched for
no_matrix_names() { ! job_names "$1" | cut -f2- | grep -qF '${{'; }
# 6. Every job declares one, so no check run ever reports under a bare job id.
every_job_named() {
  local ids named
  ids="$(job_ids "$1" | sort)"
  named="$(job_names "$1" | cut -f1 | sort)"
  [[ -n "$ids" && "$ids" == "$named" ]]
}

check() { # <workflow> — one violation tag per broken rule, non-zero if any
  local f="$1" bad=0
  declares_labeled "$f" || {
    echo "[labeled-type] pull_request does not declare the labeled activity type"
    bad=1
  }
  declares_types "$f" || {
    echo "[types-declared] pull_request declares no activity types (GitHub's default excludes labeled)"
    bad=1
  }
  declares_merge_group "$f" || {
    echo "[merge-group] the merge_group trigger is gone"
    bad=1
  }
  macos_reads_label "$f" || {
    echo "[macos-label] no job reads the macos label, so the opt-in macOS shards can never run on a PR"
    bad=1
  }
  no_matrix_names "$f" || {
    echo "[plain-name] a job name contains a matrix expression, which GitHub prints raw when that job is skipped"
    bad=1
  }
  every_job_named "$f" || {
    echo "[job-names] a job declares no fixed name: $(comm -23 <(job_ids "$f" | sort) <(job_names "$f" | cut -f1 | sort) | tr '\n' ' ')"
    bad=1
  }
  return "$bad"
}

# ---- the live workflow ---------------------------------------------------------------------
OUT="$(check "$WF" 2>&1)"
RC=$?
if [[ $RC -eq 0 ]]; then
  pass "live" "ci.yml declares labeled + its types, keeps merge_group, the macOS gate reads the label, and every job name is a literal"
else
  fail "live" "$OUT"
fi
# The one fact a reader cannot see: a label added to an open PR must start a run,
# so the declared set has to keep GitHub's three defaults and add `labeled`.
BLOCK="$(pr_block "$WF" | sed 's/#.*//')"
MISSING=""
for t in opened synchronize reopened labeled; do
  printf '%s\n' "$BLOCK" | grep -qw "$t" || MISSING="$MISSING $t"
done
[[ -z "$MISSING" ]] && pass "superset" "the declared types keep GitHub's three defaults and add labeled" ||
  fail "superset" "the types are missing:$MISSING"

# ---- mutations: each rule must reject the reversal it exists for ----------------------------
expect_fail() { # <label> <expected tag> <mutated workflow>
  local label="$1" want="$2" out rc
  out="$(check "$3" 2>&1)"
  rc=$?
  if [[ $rc -eq 0 ]]; then
    fail "$label" "the check passed a workflow it must reject"
  elif [[ "$out" != *"[$want]"* ]]; then
    fail "$label" "rejected, but not with [$want]: $out"
  else
    pass "$label" "$(printf '%s\n' "$out" | grep -F "[$want]" | head -n 1)"
  fi
}

# The label is dropped from the list: the hatch needs a push again.
cp "$WF" "$SCRATCH/labeled-gone.yml"
sed -i.bak 's/, labeled\]/]/' "$SCRATCH/labeled-gone.yml"
expect_fail "labeled-gone" "labeled-type" "$SCRATCH/labeled-gone.yml"

# The types line is deleted: back to the default set, which excludes labeled.
cp "$WF" "$SCRATCH/types-gone.yml"
sed -i.bak '/^    types: \[opened, synchronize, reopened, labeled\]$/d' "$SCRATCH/types-gone.yml"
expect_fail "types-gone" "types-declared" "$SCRATCH/types-gone.yml"

# The queue trigger disappears while the types stay: a PR green here can wedge the queue.
cp "$WF" "$SCRATCH/merge-group-gone.yml"
sed -i.bak '/^  merge_group:$/d' "$SCRATCH/merge-group-gone.yml"
expect_fail "merge-group-gone" "merge-group" "$SCRATCH/merge-group-gone.yml"

# The macOS job stops reading the label: the declared type would then start runs
# that can never produce a macOS shard.
cp "$WF" "$SCRATCH/macos-gate-gone.yml"
sed -i.bak "s/contains(github.event.pull_request.labels.\*.name, 'macos')/true/" "$SCRATCH/macos-gate-gone.yml"
expect_fail "macos-gate-gone" "macos-label" "$SCRATCH/macos-gate-gone.yml"

# A pristine copy passes the same checks, so a mutation above is the only difference.
cp "$WF" "$SCRATCH/pristine.yml"
OUT="$(check "$SCRATCH/pristine.yml" 2>&1)"
RC=$?
[[ $RC -eq 0 ]] && pass "copy-green" "a copy of ci.yml passes the same checks" ||
  fail "copy-green" "a pristine copy was rejected: $OUT"

# A matrix expression comes back into a job name: a skipped leg then reports under
# raw YAML instead of a name a reader can map to a check.
cp "$WF" "$SCRATCH/matrix-name.yml"
sed -i.bak 's|^    name: Script tests (macOS)$|    name: macOS — suites (${{ matrix.shard }})|' "$SCRATCH/matrix-name.yml"
expect_fail "matrix-name" "plain-name" "$SCRATCH/matrix-name.yml"

# A job loses its name: its check run falls back to the bare job id.
cp "$WF" "$SCRATCH/name-gone.yml"
sed -i.bak '/^    name: Rust lint$/d' "$SCRATCH/name-gone.yml"
expect_fail "name-gone" "job-names" "$SCRATCH/name-gone.yml"

echo "=== results: $PASS passed, $FAIL failed ==="
[[ $FAIL -eq 0 ]] || exit 1
exit 0
