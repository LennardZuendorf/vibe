#!/usr/bin/env bash
# vibe-spec: literal-file
# Paid eval of the spec agents (D63): headless runs of the claude CLI on a copy of the
# example spec root with planted errors. About $0.20 per run and case.
#
# validator     passes when its report names every error in errors.tsv
# consolidator  proposals, then "apply: all" with their text, on a duplicated requirement
#               and a stale note; passes when every requirement title and decision file is
#               still there, the stale note is gone and the requirement occurs once
#
# Usage: run.sh --yes-spend validator|consolidator...
set -euo pipefail

usage() {
  echo "planted: run.sh --yes-spend validator|consolidator... (about \$0.20 per run and case); not run" >&2
  exit 2
}
[[ "${1:-}" == "--yes-spend" && $# -ge 2 ]] || usage
shift
for case_name in "$@"; do
  case "$case_name" in validator | consolidator) ;; *) usage ;; esac
done
command -v claude >/dev/null 2>&1 || { echo "planted: claude CLI not found; not run" >&2; exit 2; }

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(cd "$here/../../../.." && pwd)"
(cd "$repo" && cargo build -q -p vibe -p vibe-spec)
export PATH="$repo/target/debug:$PATH"
work="$(mktemp -d)"
trap 'rm -rf "${work:?}"' EXIT

commit() {
  git -C "$1" add -A
  git -C "$1" -c user.name=eval -c user.email=eval@invalid -c commit.gpgsign=false commit -qm "$2"
}

# project <name>: a committed copy of the clean example, with the agents installed.
project() {
  local dir="$work/$1"
  mkdir -p "$dir/docs" "$dir/.claude/agents" "$dir/src/billing"
  cp -R "$repo/spec/reference/example" "$dir/docs/spec"
  cp "$repo"/spec/agents/spec-*.md "$dir/.claude/agents/"
  cp "$repo/spec/reference/review-checklist.md" "$dir/.claude/"
  echo code >"$dir/src/billing/app.txt"
  git -C "$dir" init -q
  commit "$dir" example
  echo "$dir"
}

# ask <dir> <agent> <task>: prints the agent's report.
ask() {
  (cd "$1" && claude -p "Use the $2 agent with this task, then print its report verbatim: $3" \
    --model haiku --setting-sources project --permission-mode acceptEdits \
    --allowedTools "Agent,Task,Read,Write,Edit,Grep,Glob,Bash" </dev/null)
}

# Every requirement title and decision file.
rules() {
  (cd "$1/docs/spec" && { grep -rh '^### Requirement:' . || true; } | sort -u && find . -path './decisions/*' | sort)
}

failed=0
for case_name in "$@"; do
  dir="$(project "$case_name")"
  if [[ "$case_name" == validator ]]; then
    # The planted change: the example's edited notes, and one decision gone.
    cp -R "$here/spec/." "$dir/docs/spec/"
    rm "$dir/docs/spec/decisions/use-sqlite.md"
    report="$(ask "$dir" spec-validator "check the uncommitted change under docs/spec. Checklist: .claude/review-checklist.md")"
    printf '%s\n' "$report"
    while IFS=$'\t' read -r pattern what; do
      [[ "$pattern" == \#* ]] && continue
      grep -qiE "$pattern" <<<"$report" || { echo "FAIL validator: missed $what"; failed=1; }
    done <"$here/errors.tsv"
  else
    cp -R "$here/consolidate/." "$dir/docs/spec/"
    commit "$dir" planted
    before="$(rules "$dir")"
    proposals="$(ask "$dir" spec-consolidator "propose consolidations of the spec")"
    printf '%s\n' "$proposals"
    ask "$dir" spec-consolidator "apply: all
$proposals"
    after="$(rules "$dir")"
    # A title or file may be new; none may be gone.
    gone="$(comm -23 <(sort <<<"$before") <(sort <<<"$after"))"
    [[ -z "$gone" ]] || { printf 'FAIL consolidator: gone:\n%s\n' "$gone"; failed=1; }
    [[ ! -e "$dir/docs/spec/concepts/old-refunds.md" ]] ||
      { echo "FAIL consolidator: the stale note is still there"; failed=1; }
    count="$({ grep -rhx '### Requirement: A refund never exceeds what was paid' "$dir/docs/spec" || true; } | wc -l)"
    [[ "$count" -eq 1 ]] ||
      { echo "FAIL consolidator: the duplicated requirement occurs $count times"; failed=1; }
  fi
done
[[ "$failed" -eq 0 ]] && echo PASS
exit "$failed"
