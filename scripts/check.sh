#!/usr/bin/env bash
# The checks, named as CI names its jobs. Each CI job runs exactly one of these.
#
# usage: check.sh spec|spec-pre-merge-report|lint|test|docs|e2e|audit
#        check.sh check [--all | --base <ref>]   what a pull request runs for your changes
#                                                (default: --base origin/main)
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
SELF="$ROOT/scripts/check.sh"
cd "$ROOT"

# Root passes every file-mode check, so tests that expect a refusal would fail. Run without
# the two capabilities that do it.
unprivileged() {
  [ "$(id -u)" -eq 0 ] && [ -z "${VIBE_CHECK_REEXEC:-}" ] && command -v setpriv >/dev/null || return 0
  local caps=-dac_override,-dac_read_search
  setpriv "--bounding-set=$caps" "--inh-caps=$caps" true 2>/dev/null || return 0
  VIBE_CHECK_REEXEC=1 exec setpriv "--bounding-set=$caps" "--inh-caps=$caps" bash "$SELF" "$@"
}

do_spec() {
  cargo run -q --locked -p vibe-spec -- validate --strict
  cargo run -q --locked -p vibe-spec -- check-drift
}

# A tool this machine lacks is reported; in CI it is a failure.
optional() { # optional <tool> <command...>
  if command -v "$1" >/dev/null; then shift; "$@"; return; fi
  echo "lint: $1 is not installed" >&2
  [ -z "${CI:-}" ]
}

do_lint() {
  cargo fmt --all --check
  cargo clippy --workspace --all-targets --locked -- -D warnings
  git ls-files -z '*.sh' | xargs -0 shellcheck
  optional actionlint actionlint
  # CI runs cargo-deny in its own step, with the published action.
  if [ -z "${CI:-}" ]; then optional cargo-deny cargo deny check; fi
}

do_test() {
  local failed=() suite
  # Some tests run the hook engine in-process and would follow a session's project.
  env -u CLAUDE_PROJECT_DIR cargo test --workspace --locked --no-fail-fast || failed+=("cargo test")
  # A Claude Code session exports CLAUDE_PROJECT_DIR; no script suite may depend on it.
  for suite in scripts/changes.test.sh tests/ci-verdict-gate.sh tests/install-bootstrap.sh \
    tests/release-package.sh tests/release-homebrew.sh \
    tests/release-publish-immutable.sh tests/ci-retry.sh tests/status-screen.test.sh; do
    echo "### $suite"
    CLAUDE_PROJECT_DIR="$ROOT" bash "$suite" || failed+=("$suite")
  done
  echo "### eval/selftest.py"
  CLAUDE_PROJECT_DIR="$ROOT" python3 eval/selftest.py || failed+=("eval/selftest.py")
  [ "${#failed[@]}" -eq 0 ] && return 0
  printf 'test: FAILED %s\n' "${failed[@]}" >&2
  return 1
}

# The tests that read README.md, AGENTS.md and docs/: enough when only prose changed.
do_docs() {
  cargo test --locked -p vibe --test docs_truth --test readme_recipe --test frontmatter \
    --test changelog
  cargo test --locked -p vibe --lib repoinit::
}

# Installs the built vibe into a clean HOME, starts the real Claude Code against a local
# stub and checks the request it sends. No model, no secret.
do_e2e() {
  cargo build --locked -p vibe
  eval/probe
}

do_audit() { cargo deny check advisories; }

do_check() {
  local out base=(--local origin/main)
  case ${1:-} in
    --all) base=(--all) ;;
    --base) base=(--local "${2:?--base needs a ref}") ;;
    '') ;;
    *) echo "check: unknown argument $1" >&2; return 2 ;;
  esac
  out=$(bash scripts/changes.sh "${base[@]}")
  want() { grep -qx "$1=true" <<<"$out"; }
  if want spec; then do_spec; fi
  if want lint; then do_lint; fi
  if want test; then do_test; elif want docs; then do_docs; fi
  if want e2e; then
    if command -v claude >/dev/null; then do_e2e; else echo "check: e2e SKIPPED, no claude CLI" >&2; fi
  fi
}

task=${1:-check}
[ $# -eq 0 ] || shift
case $task in
  test|check) unprivileged "$task" "$@" ;;
esac
case $task in
  spec|lint|test|docs|e2e|audit) "do_$task" ;;
  spec-pre-merge-report)
    if cargo run -q --locked -p vibe-spec -- validate --strict --pre-merge; then
      echo "spec pre-merge report: passed"
    else
      status=$?
      echo "spec pre-merge report: exit $status (report only)"
    fi
    ;;
  check) do_check "$@" ;;
  *) echo "usage: check.sh spec|spec-pre-merge-report|lint|test|docs|e2e|audit|check [--all|--base <ref>]" >&2; exit 2 ;;
esac
