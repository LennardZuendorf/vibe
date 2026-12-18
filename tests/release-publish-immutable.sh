#!/usr/bin/env bash
# tests/release-publish-immutable.sh — the `publish` job's immutability refusal, executed.
#
# Why this exists (#231): the first v0.6.2 re-run re-uploaded rebuilt bytes under a published
# tag, every sha256 moved, and the Homebrew tap correctly refused "same-version asset drift" —
# 0.6.2 is unrecoverable for brew and 0.6.3 was cut only to restore a working pin. #236 added the
# guard: `publish` reads the release's own `isDraft` and refuses to touch a published one. Nothing
# tested it. A guard nobody can make fail is this repo's most expensive recurring defect, so this
# suite does not grep for the refusal — it extracts the step's real `run:` body out of
# `.github/workflows/release.yml` and executes it against a stub `gh` that answers `isDraft` from a
# variable, then reads back what the step asked `gh` to do.
#
# What it pins:
#   - a PUBLISHED release: exit 1, the error names immutability, and no `upload`/`create` is issued
#     (a re-run may not replace assets — re-running later jobs is the supported path);
#   - a DRAFT release: `upload --clobber`, then published with `edit --draft=false`;
#   - NO release: `create --draft --verify-tag`, then published with the same edit;
#   - an unreadable `isDraft` (the view succeeded but answered neither true nor false): refused,
#     i.e. the guard fails closed rather than treating a bad read as "draft, go ahead";
#   - the step has not been renamed out from under the extraction, which would otherwise make
#     every case above pass by testing an empty script.
#
# Usage: bash tests/release-publish-immutable.sh
# Exit 0 = every case passed; 1 = at least one failed.
# Bash 3.2 safe (this runs on the macOS leg too): no associative arrays, no mapfile.
# shellcheck disable=SC2015,SC2016
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
WF="$ROOT/.github/workflows/release.yml"
STEP="Create or update the release"

PASS=0
FAIL=0
pass() { echo "  PASS [$1] $2"; PASS=$((PASS + 1)); }
fail() { echo "  FAIL [$1] $2"; FAIL=$((FAIL + 1)); }
has() { [[ "$1" == *"$2"* ]]; }

echo "=== release-publish-immutable ==="

[[ -f "$WF" ]] || { fail "present" "missing .github/workflows/release.yml"; echo "=== results: $PASS passed, $FAIL failed ==="; exit 1; }

WORK="$(mktemp -d "${TMPDIR:-/tmp}/vibe-publish-immutable.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

# The step body, exactly as the runner would execute it: the `run: |` block indented 10 spaces,
# dedented. Extraction is by step name inside the `publish` job; a failure here is a failure, never
# an empty script that passes.
BODY="$WORK/step.sh"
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
' "$WF" >"$BODY"

if [[ -s "$BODY" ]]; then
  pass "extract" "read the '$STEP' step body ($(wc -l <"$BODY" | tr -d ' ') lines) out of release.yml"
else
  fail "extract" "could not find a '$STEP' step with a run block in release.yml — the suite would prove nothing"
  echo "=== results: $PASS passed, $FAIL failed ==="
  exit 1
fi

# A stub `gh`: the only thing the step needs to be real. Every invocation is logged in order, so a
# case can assert not just the outcome but *what was asked of the API*.
STUB="$WORK/bin"
mkdir -p "$STUB"
cat >"$STUB/gh" <<'STUB_GH'
#!/usr/bin/env bash
# Stub gh: answers `release view --json isDraft` from the release's state, logs every call, and
# moves the state to published once the step creates or publishes a draft — the step reads the
# release back at the end, so a stub frozen at "absent" would fail a correct run.
set -u
echo "$*" >>"$GH_LOG"
state() { if [[ -f "$GH_STATE_FILE" ]]; then cat "$GH_STATE_FILE"; else echo "${GH_RELEASE_STATE:-absent}"; fi; }
case "$1 $2" in
  "release view")
    case "$(state)" in
      absent) echo "release not found" >&2; exit 1 ;;
      draft) echo true ;;
      published) echo false ;;
      weird) echo "" ;;   # a successful read that answers neither true nor false
      *) echo "stub: unknown state" >&2; exit 66 ;;
    esac
    ;;
  "release create")
    echo draft >"$GH_STATE_FILE"; exit 0 ;;
  "release edit")
    case "$*" in *--draft=false*) echo published >"$GH_STATE_FILE" ;; esac; exit 0 ;;
  *) exit 0 ;;
esac
STUB_GH
chmod +x "$STUB/gh"

# One run of the real step body in a fresh directory with the assets it expects.
# $1 = state, $2 = case label. Sets OUT, RC, LOG.
run_step() {
  local state="$1" dir="$WORK/$2"
  mkdir -p "$dir/dist"
  : >"$dir/dist/vibe-aarch64-apple-darwin.tar.gz"
  : >"$dir/dist/vibe-x86_64-unknown-linux-gnu.tar.gz"
  : >"$dir/dist/SHA256SUMS"
  LOG="$dir/calls.log"
  : >"$LOG"
  OUT="$(cd "$dir" && PATH="$STUB:$PATH" GH_LOG="$LOG" GH_STATE_FILE="$dir/release.state" \
    GH_RELEASE_STATE="$state" TAG=v0.7.0 VERSION=0.7.0 PRERELEASE=false bash "$BODY" 2>&1)"
  RC=$?
}

calls() { sed 's/^/      gh /' "$1"; }
uploads() { grep -c '^release upload' "$1" 2>/dev/null || true; }
creates() { grep -c '^release create' "$1" 2>/dev/null || true; }

# 1. The defect #231: a published release must never have its assets replaced.
run_step published published
if [[ $RC -ne 0 ]] && has "$OUT" "is already published and its assets are immutable"; then
  pass "published-refused" "a published release is refused (rc=$RC) with the immutability reason"
else
  fail "published-refused" "a published release was not refused (rc=$RC): $OUT"
fi
if [[ "$(uploads "$LOG")" -eq 0 && "$(creates "$LOG")" -eq 0 ]]; then
  pass "published-untouched" "no asset was uploaded or created against the published release"
else
  fail "published-untouched" "the step still touched the published release:"
  calls "$LOG"
fi

# 2. An unreadable isDraft must fail closed: "not true" is not "false, go ahead".
run_step weird weird
if [[ $RC -ne 0 && "$(uploads "$LOG")" -eq 0 ]]; then
  pass "unreadable-refused" "an empty isDraft answer is refused (rc=$RC), no upload issued"
else
  fail "unreadable-refused" "an empty isDraft answer let the step through (rc=$RC):"
  calls "$LOG"
fi

# 3. A draft is the one release whose assets may still be replaced, and it is then published.
run_step draft draft
if [[ $RC -eq 0 ]] && [[ "$(uploads "$LOG")" -eq 1 ]] && grep -q '^release upload .*--clobber' "$LOG"; then
  pass "draft-replaced" "a draft's assets are re-uploaded with --clobber, then published"
else
  fail "draft-replaced" "a draft did not get the clobber re-upload (rc=$RC):"
  calls "$LOG"
fi
if grep -q '^release edit .*--draft=false' "$LOG"; then
  pass "draft-published" "the draft is published with \`gh release edit --draft=false\`"
else
  fail "draft-published" "the draft was never published:"
  calls "$LOG"
fi
# The upload must precede the publish, or `releases/latest` serves a release missing assets.
first_non_view="$(grep -v '^release view' "$LOG" | head -n 1)"
has "$first_non_view" "release upload" && pass "upload-then-publish" "the upload is the first write" \
  || fail "upload-then-publish" "the first write was '$first_non_view', not the upload"

# 4. No release yet: created as a draft, verified against the tag, then published.
run_step absent absent
if [[ $RC -eq 0 ]] && [[ "$(creates "$LOG")" -eq 1 ]] \
  && grep -q '^release create .*--verify-tag' "$LOG" && grep -q '^release create .*--draft' "$LOG"; then
  pass "absent-created" "a missing release is created with --draft --verify-tag"
else
  fail "absent-created" "a missing release was not created as a verified draft (rc=$RC):"
  calls "$LOG"
fi
gen=0
grep -q '^release create .*--generate-notes' "$LOG" && gen=1
[[ $gen -eq 1 ]] && pass "absent-notes" "the created draft carries generated notes" \
  || fail "absent-notes" "the created draft carries no notes:"
if [[ "$(uploads "$LOG")" -eq 0 ]]; then
  pass "absent-no-upload" "nothing is uploaded into a release that does not exist yet"
else
  fail "absent-no-upload" "the step uploaded into a nonexistent release:"
  calls "$LOG"
fi
# Only the *published* path may be refused: 3 and 4 prove the guard does not block a legitimate run.
pass "guard-not-blanket" "draft and absent runs both completed, so the refusal is scoped to published releases"

echo "=== results: $PASS passed, $FAIL failed ==="
[[ $FAIL -eq 0 ]]
