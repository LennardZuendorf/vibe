#!/usr/bin/env bash
# Which checks can the changed files affect? The one rule list behind .github/workflows/ci.yml
# and `task check`. The rules name what may be SKIPPED: a file no rule matches runs everything.
#
# usage: changes.sh --all
#        changes.sh --base <ref>      HEAD against the merge base with <ref> (pull requests)
#        changes.sh --since <sha>     HEAD against an ancestor of it (pushes)
#        changes.sh --local <ref>     like --base, plus uncommitted and untracked files
# Run it from the repository root. It prints key=true|false lines on stdout:
#   spec   vibe-spec validate and check-drift on this repository's own spec tree
#   lint   format, clippy, cargo-deny, shellcheck, actionlint
#   test   the whole test suite
#   docs   the tests that read the repository's prose (part of `test`; alone without it)
#   macos  the test suite again on macOS
#   e2e    what the built binary makes a real agent receive (eval/probe)
set -euo pipefail

spec=false lint=false test=false docs=false macos=false e2e=false

emit() {
  printf 'spec=%s\nlint=%s\ntest=%s\ndocs=%s\nmacos=%s\ne2e=%s\n' \
    "$spec" "$lint" "$test" "$docs" "$macos" "$e2e"
}
everything() { spec=true lint=true test=true docs=true macos=true e2e=true; }
all() { printf 'changes: running everything (%s)\n' "$1" >&2; everything; emit; exit 0; }

# A Rust file may skip macOS only when nothing in it talks to the operating system.
PLATFORM='target_os|cfg!?\(.*(unix|windows)|std::os::|std::process|Command::new|symlink|canonicalize|fs::rename|set_permissions|sync_all'
platform() { # platform <path>; a file that is gone counts as sensitive
  [ ! -f "$1" ] || grep -qE "$PLATFORM" "$1"
}

classify() { # classify <status> <path>
  local status=$1 path=$2
  case $path in
    .github/ISSUE_TEMPLATE/*) ;;
    # The rules, the runners, the build and dependency config, and shared test helpers.
    .github/*|scripts/changes.sh|scripts/changes.test.sh|scripts/check.sh|Taskfile.yml|\
    Cargo.toml|*/Cargo.toml|Cargo.lock|rust-toolchain.toml|deny.toml|*/build.rs|\
    crates/*/tests/common/*|crates/*/tests/support/*) everything ;;
    docs/spec/*|docs/superpowers/*) spec=true ;;
    CHANGELOG.md) docs=true ;;
    LICENSE|docs/img/*) ;;
    # The UI style tests read the brand tokens.
    docs/brand/*) test=true ;;
    install.sh|scripts/package-release.sh|packaging/*) lint=true test=true macos=true ;;
    # Run weekly against the published release.
    scripts/check-brew-install.sh) lint=true ;;
    crates/*)
      test=true
      case $path in
        *.rs) lint=true; if platform "$path"; then macos=true; fi ;;
      esac
      # The status screen drives a terminal, which differs between systems.
      case $path in crates/vibe/src/board/*|crates/vibe/src/cmd/board.rs) macos=true ;; esac
      case $path in
        crates/*/tests/*) lint=true ;;
        *) e2e=true ;;
      esac
      case $path in crates/vibe-spec/*) spec=true ;; esac ;;
    contracts/*) test=true ;;
    eval/*) test=true e2e=true ;;
    tests/behaviour/*) test=true macos=true ;;
    tests/*.sh) lint=true test=true macos=true ;;
    tests/*) test=true ;;
    # Prose that tests and spec links read.
    AGENTS.md|CLAUDE.md|README.md|docs/*.md|*/README.md|flow/AGENTS.md|spec/AGENTS.md)
      docs=true spec=true ;;
    # Markdown and data that ship to users are code.
    flow/*|spec/*|vibe/*|quick/*|strategy/*|review/*|tasks/*|config/*|debug/*|memory/*) test=true e2e=true ;;
    *) printf 'changes: no rule for %s\n' "$path" >&2; everything ;;
  esac
  case $path in *.sh) lint=true ;; esac
  # A file that goes away can break a link in the spec or a path the docs name.
  if [ "$status" = D ]; then spec=true docs=true; fi
}

mode=${1:-}
case $mode in
  --all) all "requested" ;;
  --base|--since|--local) ref=${2:-} ;;
  *) echo "usage: changes.sh --all | --base <ref> | --since <sha> | --local <ref>" >&2; exit 2 ;;
esac

git rev-parse --verify --quiet "${ref:-none}^{commit}" >/dev/null || all "base not found: ${ref:-none}"
base=$(git merge-base "$ref" HEAD 2>/dev/null) || all "no merge base with $ref"
if [ "$mode" = --since ] && ! git merge-base --is-ancestor "$ref" HEAD 2>/dev/null; then
  all "$ref is not an ancestor of HEAD"
fi

list=$(mktemp)
trap 'rm -f "$list"' EXIT
# --no-renames reports a rename as a deletion and an addition, so both paths are classified.
if [ "$mode" = --local ]; then
  git diff --name-status --no-renames -z "$base" -- >"$list" || all "git diff failed"
  others=$(mktemp)
  git ls-files -z --others --exclude-standard >"$others" || all "git ls-files failed"
  while IFS= read -r -d '' f; do printf 'A\0%s\0' "$f" >>"$list"; done <"$others"
  rm -f "$others"
else
  git diff --name-status --no-renames -z "$base" HEAD -- >"$list" || all "git diff failed"
fi

n=0
while IFS= read -r -d '' status && IFS= read -r -d '' f; do
  classify "$status" "$f"
  n=$((n + 1))
done <"$list"
[ "$n" -gt 0 ] || all "empty comparison"
printf 'changes: %d file(s) since %s\n' "$n" "$base" >&2
emit
