#!/usr/bin/env bash
# tests/check-brew-install.sh — hermetic tests for scripts/check-brew-install.sh and the
# brew-install workflow that calls it. No Homebrew, no network: this pins the *shape* of the
# gate (its own run — a daily schedule against the latest stable release, plus dispatch — on both
# hosts, the version resolved at run time and never pinned, fully-qualified formula names, a cold
# tap), while the gate itself is proven by real runs — a dispatch after the tap carries a tag, and
# the mutation run recorded in the PR that pointed TAP_URL at a scratch tap carrying a broken cask.
#
# It has pinned two other shapes, and both are lessons:
#   - `on: release: published`, the tag from the event payload, and a prerelease skip. That trigger
#     starts no run — release.yml publishes with GITHUB_TOKEN and GitHub ignores that token's
#     events — so the workflow had never run automatically (#219).
#   - a job of `release.yml` that waited `WAIT_SECONDS` for the tap. The tap merges its formula
#     through a human-approved `Verify tap` run, so it carries a tag tens of minutes after
#     publish; v0.6.2 and v0.6.3 both went red on that wait while the tap caught up minutes later.
#     The gate is now its own scheduled run, and `schedule:` + `releases/latest` are pinned here so
#     it cannot drift back to a release-run job or to a remembered tag.
#
# Usage: bash tests/check-brew-install.sh
# Exit 0 = every check passed; 1 = at least one failed.
# The `cond && pass || fail` reporting idiom is intentional: pass()/fail() always return 0.
# SC2016: the single-quoted patterns below match the gate's *source text*, not this shell.
# shellcheck disable=SC2015,SC2016
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
GATE="$ROOT/scripts/check-brew-install.sh"
WF="$ROOT/.github/workflows/brew-install.yml"

PASS=0
FAIL=0
pass() { echo "  PASS [$1] $2"; PASS=$((PASS + 1)); }
fail() { echo "  FAIL [$1] $2"; FAIL=$((FAIL + 1)); }
has() { [[ "$1" == *"$2"* ]]; }

echo "=== check-brew-install ==="

missing=0
for f in "$GATE" "$WF"; do
  [[ -f "$f" ]] || { fail "present" "missing ${f#"$ROOT"/}"; missing=1; }
done
[[ $missing -eq 0 ]] || { echo "=== results: $PASS passed, $FAIL failed ==="; exit 1; }
pass "present" "gate script and brew-install workflow exist"
[[ -x "$GATE" ]] && pass "executable" "the gate script is executable" || fail "executable" "the gate script is not executable"

# The version assertion must come from the tag. A literal there turns the next bump into a red
# leg that reads like a regression, which is the defect this gate exists to avoid.
plan() { TAG="$1" bash "$GATE" --plan 2>&1; }
out=$(plan v0.5.0); rc=$?
has "$out" "version=0.5.0" && [[ $rc -eq 0 ]] && pass "derive-stable" "v0.5.0 -> version 0.5.0" || fail "derive-stable" "v0.5.0 did not derive 0.5.0 (rc=$rc): $out"
out=$(plan v0.6.0-rc); rc=$?
has "$out" "version=0.6.0-rc" && [[ $rc -eq 0 ]] && pass "derive-prerelease" "v0.6.0-rc -> version 0.6.0-rc" || fail "derive-prerelease" "v0.6.0-rc did not derive 0.6.0-rc (rc=$rc): $out"
out=$(plan v1.2.3); rc=$?
has "$out" "version=1.2.3" && pass "derive-any" "the version tracks the tag, not this tree's Cargo version" || fail "derive-any" "v1.2.3 did not derive 1.2.3 (rc=$rc): $out"

# The formula is always used fully qualified: `brew test vibe-kit` is ambiguous the moment
# another tap carries that name, and the tap is shared with sibling projects.
out=$(plan v0.5.0)
has "$out" "formula=LennardZuendorf/tap/vibe-kit" && pass "qualified" "the formula is fully qualified" || fail "qualified" "the plan does not name the tap-qualified formula: $out"

for bad in 0.5.0 v0.5 v0.5.0- '' v0.5.0-.rc ; do
  TAG="$bad" bash "$GATE" --plan >/dev/null 2>&1
  rc=$?
  [[ $rc -eq 1 ]] && pass "reject-tag" "rejects malformed tag '${bad:-<empty>}'" || fail "reject-tag" "accepted malformed tag '${bad:-<empty>}' (rc=$rc)"
done
TAG=v0.5.0 bash "$GATE" --bogus >/dev/null 2>&1
[[ $? -eq 2 ]] && pass "usage" "an unknown argument exits 2" || fail "usage" "an unknown argument did not exit 2"

# Code lines only (comments carry version examples): the assertion compares against $VERSION,
# never a literal version string.
code=$(sed 's/#.*//' "$GATE")
has "$code" 'vibe $VERSION' && pass "version-from-variable" "the version assertion compares against \$VERSION" || fail "version-from-variable" "the version assertion does not use \$VERSION"
if grep -Eq 'vibe [0-9]+\.[0-9]+' <<<"$code"; then
  fail "no-version-literal" "a version literal appears in live code: $(grep -Eo 'vibe [0-9]+\.[0-9]+' <<<"$code" | head -n 1)"
else
  pass "no-version-literal" "no version literal in live code"
fi

# Cold tap: untap and remove the clone before tapping, so the load is proven from nothing.
untap_line=$(grep -n 'brew untap' "$GATE" | head -n 1 | cut -d: -f1)
tap_line=$(grep -nE '^ *brew tap ' "$GATE" | head -n 1 | cut -d: -f1)
[[ -n "$untap_line" && -n "$tap_line" && $untap_line -lt $tap_line ]] && pass "cold-tap" "untaps before tapping" || fail "cold-tap" "the tap is not untapped before it is tapped"

# Every brew verb that acts on the package uses the fully-qualified name.
for verb in install test uninstall; do
  has "$code" "brew $verb \"\$QUALIFIED\"" && pass "qualified-$verb" "brew $verb uses the fully-qualified name" || fail "qualified-$verb" "brew $verb does not use \$QUALIFIED"
done

# A sibling project's formula must never be part of this gate: an arch refusal there is not a
# vibe failure (shards-cli has no arm64 Linux build).
if grep -Eq 'brew (install|test|uninstall) [^$"]*(shards)' "$GATE"; then
  fail "no-siblings" "the gate installs a sibling project's package"
else
  pass "no-siblings" "the gate touches only its own formula"
fi

# TAP_URL is what makes the gate provable: point it at a scratch tap and the cold-tap failure
# reproduces locally.
has "$code" 'brew tap "$TAP" "$TAP_URL"' && pass "mutable" "TAP_URL can redirect the tap for a mutation run" || fail "mutable" "the tap cannot be redirected"

# --- the workflow that calls it ------------------------------------------------------------
wf=$(cat "$WF")
# The gate must be reachable: a trigger on `release: published` would never start a run here
# (release.yml publishes with GITHUB_TOKEN), which is how this workflow stayed unrun (#219).
if grep -qE '^  release:' "$WF"; then
  fail "no-dead-trigger" "declares \`on: release:\`, an event a GITHUB_TOKEN run cannot raise, so it never runs (#219)"
else
  pass "no-dead-trigger" "is not triggered by release: published"
fi
has "$wf" 'workflow_dispatch:' && has "$wf" 'tag:' && pass "manual" "can re-check a tag by dispatch" || fail "manual" "has no tag input for a manual run"
# The automatic path is a schedule, and it must follow the newest stable release: a scheduled run
# that remembered a tag would be checking a version users no longer install.
has "$wf" 'schedule:' && pass "scheduled" "runs on its own schedule" || fail "scheduled" "has no schedule, and release.yml no longer calls it, so nothing would run the gate"
has "$wf" 'releases/latest' && pass "latest-stable" "resolves the newest stable release when no tag is given" || fail "latest-stable" "does not resolve releases/latest, so a scheduled run cannot know which release to check"
# A release-run job was the shape that red the run on a race it could not win: the tap merges
# through a human-approved run tens of minutes after publish. Being called is the regression.
if has "$wf" 'workflow_call:'; then
  fail "not-a-release-job" "declares workflow_call, so release.yml can make it a blocking leg again"
else
  pass "not-a-release-job" "is not callable, so it cannot become a job of the release run"
fi
has "$wf" 'ubuntu-latest' && has "$wf" 'macos-latest' && pass "both-hosts" "runs on ubuntu-latest and macos-latest" || fail "both-hosts" "does not run on both hosted OSes"
has "$wf" 'bash scripts/check-brew-install.sh' && pass "calls-gate" "calls the gate script verbatim" || fail "calls-gate" "does not call scripts/check-brew-install.sh"
has "$wf" 'inputs.tag' && pass "tag-from-input" "takes the tag from the dispatch input" || fail "tag-from-input" "does not take the tag from inputs.tag"
# A pinned TAG value would make the leg pass or fail on a version nobody chose.
if grep -Eq 'TAG: *v?[0-9]+\.[0-9]+' <<<"$wf"; then
  fail "no-pinned-tag" "the workflow pins a literal TAG: $(grep -Eo 'TAG: *v?[0-9]+\.[0-9]+' <<<"$wf" | head -n 1)"
else
  pass "no-pinned-tag" "the workflow pins no literal TAG"
fi
# No release event remains, so no release-payload field may remain either: a leftover
# `github.event.release` read is a dead branch nobody can reach (#219).
if has "$wf" 'github.event.release'; then
  fail "no-event-payload" "still reads github.event.release, an event it no longer receives"
else
  pass "no-event-payload" "reads no release-event payload"
fi

# ubuntu runners ship no Homebrew, so a gate that only checks `brew --version` dies at exit 127
# there before installing anything. That is exactly what v0.6.2's release run hit.
has "$wf" 'Install Homebrew (Linux)' && pass "linux-homebrew" "installs Homebrew where the runner does not ship it" ||
  fail "linux-homebrew" "does not install Homebrew on Linux, so the ubuntu leg cannot run"
has "$wf" "runner.os == 'Linux'" && pass "linux-homebrew-scoped" "installs it only on Linux, where it is actually missing" ||
  fail "linux-homebrew-scoped" "installs Homebrew unconditionally, duplicating the macOS runner's own"

echo "=== results: $PASS passed, $FAIL failed ==="
[[ $FAIL -eq 0 ]] || exit 1
exit 0
