#!/usr/bin/env bash
# The rules of changes.sh, run against throwaway repositories.
set -uo pipefail

SCRIPT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)/changes.sh"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@example.invalid
export GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@example.invalid
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1

failed=0 checked=0
expect() { # expect <name> <true keys> <changes.sh args...>
  local name=$1 want=$2 got
  shift 2
  got=$("$SCRIPT" "$@" 2>/dev/null | sed -n 's/=true$//p' | tr '\n' ' ')
  got=${got% }
  checked=$((checked + 1))
  [ "$got" = "$want" ] || { echo "FAIL $name: want [$want] got [$got]"; failed=$((failed + 1)); }
}

repo() { # a fresh repository with one commit, as the working directory
  rm -rf "$tmp/repo"
  git init -q "$tmp/repo"
  cd "$tmp/repo" || exit 1
  mkdir -p docs/spec crates/vibe/src
  echo old >docs/spec/plan.md
  echo old >docs/old.md
  git add -A
  git commit -qm base
  base=$(git rev-parse HEAD)
}

ALL='spec lint test docs macos e2e'
row() { # row <path> <true keys> [content]
  repo
  mkdir -p "$(dirname "$1")"
  printf '%s\n' "${3:-new}" >"$1"
  git add -A
  git commit -qm change
  expect "$1" "$2" --base "$base"
}

row docs/spec/tech.md 'spec'
row docs/superpowers/plans/x.md 'spec'
row CHANGELOG.md 'docs'
row .github/ISSUE_TEMPLATE/bug.yml ''
row README.md 'spec docs'
row docs/cli.md 'spec docs'
row flow/README.md 'spec docs'
row flow/SKILL.md 'test e2e'
row debug/x 'test e2e'
row quick/SKILL.md 'test e2e'
row memory/SKILL.md 'test e2e'
row crates/vibe/src/pure.rs 'lint test e2e' 'fn main() {}'
row crates/vibe/src/board/rows.rs 'lint test macos e2e' 'fn main() {}'
row crates/vibe/src/cmd/board.rs 'lint test macos e2e' 'fn main() {}'
row tests/status-screen.test.sh 'lint test macos'
row crates/vibe/src/os.rs 'lint test macos e2e' 'use std::process::Command;'
row crates/vibe-spec/src/pure.rs 'spec lint test e2e' 'fn main() {}'
row crates/vibe/tests/pure.rs 'lint test' 'fn main() {}'
row crates/vibe/payload/opencode/shim.ts 'test e2e'
row install.sh 'lint test macos'
row tests/release-package.sh 'lint test macos'
row scripts/check-brew-install.sh 'lint'
row contracts/review.schema.json 'test'
row eval/score.py 'test e2e'
row Cargo.lock "$ALL"
row crates/vibe/build.rs "$ALL"
row crates/vibe/tests/common/mod.rs "$ALL"
row .github/workflows/ci.yml "$ALL"
row scripts/changes.sh "$ALL"
row something/new.txt "$ALL"

repo
expect "--all" "$ALL" --all
expect "empty comparison" "$ALL" --base "$base"
expect "unknown base" "$ALL" --base no-such-ref
expect "zero base" "$ALL" --since 0000000000000000000000000000000000000000

repo
mkdir -p docs/img crates/vibe/src
echo png >docs/img/a.png && echo 'fn main() {}' >crates/vibe/src/a.rs
git add -A && git commit -qm add
base=$(git rev-parse HEAD)
git rm -q docs/img/a.png && git commit -qm delete
expect "deletion" 'spec docs' --base "$base"

repo
echo 'fn main() {}' >crates/vibe/src/a.rs && git add -A && git commit -qm add
base=$(git rev-parse HEAD)
git mv crates/vibe/src/a.rs docs/spec/a.md && git commit -qm rename
expect "rename counts both sides" 'spec lint test docs macos e2e' --base "$base"

repo
echo dirty >>docs/spec/plan.md
echo untracked >something.txt
expect "--local sees untracked files" "$ALL" --local "$base"
rm something.txt
expect "--local sees uncommitted edits" 'spec' --local "$base"
expect "--base ignores them" "$ALL" --base "$base"

repo
git checkout -qb side && echo x >docs/spec/side.md && git add -A && git commit -qm side
side=$(git rev-parse HEAD)
git checkout -q - && echo y >LICENSE && git add -A && git commit -qm main
expect "--since a rewritten push" "$ALL" --since "$side"
expect "--base uses the merge base" '' --base "$side"

[ "$failed" -eq 0 ] || exit 1
echo "changes.test: $checked rules hold"
