#!/usr/bin/env bash
# check-release-gates.sh — the install gates are wired to something that actually runs.
#
# Why this exists (#219): `clean-install.yml` and `brew-install.yml` both declared
# `on: release: types: [published]`. `release.yml` publishes the release itself with the
# workflow's GITHUB_TOKEN, and GitHub starts no run for an event that token raises — so the two
# gates the YAML called automatic had zero runs with `event=release` in the whole history, and
# `clean-install` had one run ever, a manual dispatch. Reading the YAML cannot tell you that;
# only the runs can. This script checks the wiring that replaced it, and fails if the old shape
# comes back.
#
# The second half: the brew gate was then made a job of `release.yml`, waiting `WAIT_SECONDS`
# (300 s) for the tap to carry the tag. The tap renders and merges `Formula/vibe-kit.rb` through
# its own `Verify tap` run, which needs a human approval, so it carries a release tens of minutes
# after `publish` — v0.6.3 was published 11:22:13Z and its formula reached tap main 11:58:12Z,
# v0.6.2 the same. Both release runs therefore went red on both brew legs while the tap caught up
# minutes later: a gate that is red on every correct release reports nothing. It now runs on its
# own, daily, against the newest stable release, and this script fails if a release job calls it
# again.
#
# The rules, each reported as one VIOLATION line:
#   1. no workflow declares an `on: release:` trigger — nothing in this repository can raise it;
#   2. `release.yml` calls `clean-install.yml` as a job that waits for `publish` (`needs:` naming
#      publish), so the gate installs the release that run just published;
#   3. that called workflow is callable: `workflow_call` with a required `tag` input, reading the
#      tag from `inputs.tag` and never from `github.event.release`;
#   4. `release.yml` calls NO job of `brew-install.yml`, and `brew-install.yml` runs on its own:
#      a `schedule:` and a `workflow_dispatch:` in its `on:` block, its tag resolved from
#      `releases/latest` (so it follows every release without being re-wired), never the release
#      payload, and never a pinned literal tag;
#   5. every `uses: ./.github/workflows/<x>.yml` resolves to a file here that declares
#      `workflow_call`, so renaming a workflow cannot silently orphan a gate.
#
# Usage:
#   bash scripts/check-release-gates.sh              # this repository's .github/workflows
#   bash scripts/check-release-gates.sh <dir>        # a copy, to prove the checks can fail
# Exit 0 = every rule holds; 1 = at least one violation; 2 = no such workflows directory.
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
DIR="${1:-$ROOT/.github/workflows}"
# The workflow files are literal names, not an array: a bare array expansion under `set -u` is a
# bash-3.2 hazard (an empty array is an unbound variable there), and js-core/8 lints for it.
PUBLISHED=release.yml
REUSABLE=clean-install.yml
SCHEDULED=brew-install.yml

if [[ ! -d "$DIR" ]]; then
  echo "no workflows directory: $DIR" >&2
  exit 2
fi

VIOL=0
FILES=0
bad() { echo "VIOLATION [$1] $2"; VIOL=$((VIOL + 1)); }

# --- parsers -----------------------------------------------------------------------------------
# Every awk program lives in a function body on purpose: a program written inside `"$( … '…' … )"`
# is inside double quotes, where its single quotes are literal and `$0` expands in the wrong
# shell, and a mangled program prints nothing — which reads as a pass.

on_block() { # <file> — the lines under the top-level `on:` key
  awk '
    /^on:[[:space:]]*$/ { inc = 1; next }
    inc && /^[^[:space:]#]/ { inc = 0 }
    inc { print }
  ' "$1"
}

job_uses() { # <file> — one "<job>|<uses value>" line per job, uses empty when it has none
  awk '
    function flush() { if (id != "") print id "|" uses }
    /^jobs:[[:space:]]*$/ { jobs = 1; next }
    !jobs { next }
    /^[^[:space:]#]/ { flush(); id = ""; jobs = 0 }
    jobs && /^  [A-Za-z0-9_.-]+:[[:space:]]*$/ {
      flush()
      line = $0
      sub(/^  /, "", line)
      sub(/:[[:space:]]*$/, "", line)
      id = line
      uses = ""
      next
    }
    jobs && /^    uses:[[:space:]]*/ {
      v = $0
      sub(/^    uses:[[:space:]]*/, "", v)
      sub(/[[:space:]]+$/, "", v)
      uses = v
    }
    END { flush() }
  ' "$1"
}

tag_is_required() { # <file> — prints "yes" when the tag input is required: true
  awk '
    /^      tag:[[:space:]]*$/ { intag = 1; next }
    intag && /^      [A-Za-z0-9_-]+:/ { intag = 0 }
    intag && /required:[[:space:]]*true/ { print "yes" }
  ' "$1"
}

# --- rule 1: nothing is triggered by `release:` -----------------------------------------------
for f in "$DIR"/*.yml; do
  [[ -e "$f" ]] || continue
  FILES=$((FILES + 1))
  if on_block "$f" | grep -qE '^[[:space:]]+release:[[:space:]]*$'; then
    bad "release-trigger" "$(basename "$f") declares an \`on: release:\` trigger; this repository raises no event GITHUB_TOKEN cannot, so the trigger would never run — call the workflow as a job of release.yml (or keep it workflow_dispatch) instead"
  fi
done

# --- rules 2 and 3: the reusable gate is called by release.yml after publish, and is callable ---
gate_job_lookup() { # <workflow> — the release.yml job that calls it, if any
  local gate="$1" job uses
  while IFS='|' read -r job uses; do
    [[ -z "$job" ]] && continue
    if [[ "$uses" == "./.github/workflows/$gate" ]]; then printf '%s\n' "$job"; fi
  done < <(job_uses "$DIR/$PUBLISHED")
}

gate_block() { # <job id> — that job's own lines under `jobs:`
  awk -v id="$1" '
    /^jobs:[[:space:]]*$/ { jobs = 1; next }
    !jobs { next }
    /^[^[:space:]#]/ { jobs = 0; cur = "" }
    jobs && /^  [A-Za-z0-9_.-]+:[[:space:]]*$/ {
      line = $0
      sub(/^  /, "", line)
      sub(/:[[:space:]]*$/, "", line)
      cur = line
      next
    }
    jobs && cur == id { print }
  ' "$DIR/$PUBLISHED"
}

WIRED=""
if [[ ! -f "$DIR/$PUBLISHED" ]]; then
  bad "release-workflow" "$PUBLISHED does not exist, so no install gate can be part of the release run"
fi

if [[ ! -f "$DIR/$REUSABLE" ]]; then
  bad "missing-gate" "$REUSABLE does not exist, so that gate cannot be part of the release run"
else
  GATE_JOB=""
  [[ -f "$DIR/$PUBLISHED" ]] && GATE_JOB="$(gate_job_lookup "$REUSABLE" | head -n 1)"
  if [[ -z "$GATE_JOB" ]]; then
    [[ -f "$DIR/$PUBLISHED" ]] && bad "gate-job" "$PUBLISHED has no job that calls ./.github/workflows/$REUSABLE; that gate is not part of the release run"
  else
    if gate_block "$GATE_JOB" | grep -qE '^    needs:.*publish' || gate_block "$GATE_JOB" | grep -qE '^      - publish[[:space:]]*$'; then
      WIRED="$WIRED $REUSABLE called by $PUBLISHED job '$GATE_JOB' after publish;"
    else
      bad "gate-needs" "$PUBLISHED job '$GATE_JOB' ($REUSABLE) does not wait for publish (needs: must name publish, so the gate installs the release this run published)"
    fi
  fi

  # Rule 5: a job whose `needs` failed is SKIPPED, not run. A gate that waits on a job which can
  # fail therefore hides behind that very failure. `!cancelled()` (or `always()`) makes it run
  # anyway. plan and publish are exempt: if publish failed there is no release to install.
  needs_line="$(gate_block "${GATE_JOB:-}" | sed -n 's/^    needs:[[:space:]]*//p' | head -n 1)"
  extra_needs="$(printf '%s' "$needs_line" | tr -d '[]' | tr ',' '\n' | sed 's/^[[:space:]]*//; s/[[:space:]]*$//' | grep -vE '^(plan|publish)$' | grep -c .)"
  if [[ "${extra_needs:-0}" -gt 0 ]]; then
    if gate_block "$GATE_JOB" | grep -qE '^    if:.*(!cancelled\(\)|always\(\))'; then
      WIRED="$WIRED job '$GATE_JOB' still runs when a job it needs fails;"
    else
      bad "gate-skip" "$PUBLISHED job '$GATE_JOB' needs a job that can fail, so GitHub skips the gate when that job fails; its \`if:\` must carry !cancelled() or always()"
    fi
  fi

  if ! on_block "$DIR/$REUSABLE" | grep -qE '^[[:space:]]+workflow_call:[[:space:]]*$'; then
    bad "not-callable" "$REUSABLE is called from $PUBLISHED but declares no \`workflow_call:\` trigger, so the call cannot run"
  elif [[ -z "$(tag_is_required "$DIR/$REUSABLE")" ]]; then
    bad "tag-input" "$REUSABLE's workflow_call has no required \`tag\` input; a gate that cannot be told which release to install cannot run"
  fi
  if grep -q 'github\.event\.release' "$DIR/$REUSABLE"; then
    bad "event-tag" "$REUSABLE still reads the tag from github.event.release, an event it no longer receives — read inputs.tag"
  fi
  if ! grep -q 'inputs\.tag' "$DIR/$REUSABLE"; then
    bad "input-tag" "$REUSABLE never reads inputs.tag, so the release job's \`with: tag\` is discarded"
  fi
fi

# --- rule 4: the brew gate runs on its own, bound to the tap's pace ----------------------------
if [[ ! -f "$DIR/$SCHEDULED" ]]; then
  bad "missing-gate" "$SCHEDULED does not exist, so nothing proves the Homebrew path"
else
  if [[ -f "$DIR/$PUBLISHED" ]] && [[ -n "$(gate_job_lookup "$SCHEDULED")" ]]; then
    bad "brew-in-release" "$PUBLISHED job '$(gate_job_lookup "$SCHEDULED" | head -n 1)' calls ./.github/workflows/$SCHEDULED; the tap merges its formula through a human-approved run tens of minutes after publish, so as a job of the release run this gate can only red the run on a race — it belongs on its own schedule"
  fi
  if ! on_block "$DIR/$SCHEDULED" | grep -qE '^[[:space:]]+schedule:[[:space:]]*$'; then
    bad "brew-schedule" "$SCHEDULED declares no \`schedule:\` trigger; it is never called by $PUBLISHED, so without a schedule the Homebrew path is proven by nothing"
  fi
  if ! on_block "$DIR/$SCHEDULED" | grep -qE '^[[:space:]]+workflow_dispatch:[[:space:]]*$'; then
    bad "brew-dispatch" "$SCHEDULED is not workflow_dispatch-able, so no tag can be re-checked on demand"
  fi
  if ! grep -q 'releases/latest' "$DIR/$SCHEDULED"; then
    bad "brew-latest" "$SCHEDULED never resolves the newest stable release (\`releases/latest\`); a scheduled run must follow the release the tap is meant to carry, not a remembered tag"
  fi
  if grep -q 'github\.event\.release' "$DIR/$SCHEDULED"; then
    bad "event-tag" "$SCHEDULED reads the tag from github.event.release, an event it no longer receives — resolve \`releases/latest\` or take the dispatch input"
  fi
  if grep -Eq 'TAG:[[:space:]]*v?[0-9]+\.[0-9]+' "$DIR/$SCHEDULED"; then
    bad "brew-pinned-tag" "$SCHEDULED pins a literal TAG ($(grep -Eo 'TAG:[[:space:]]*v?[0-9]+\.[0-9]+' "$DIR/$SCHEDULED" | head -n 1)); the next bump would turn it into a red leg that reads like a regression"
  fi
  WIRED="$WIRED $SCHEDULED runs on its own schedule against the newest stable release, not as a job of $PUBLISHED;"
fi

# --- rule 5: every local reusable call resolves ------------------------------------------------
for f in "$DIR"/*.yml; do
  [[ -e "$f" ]] || continue
  while IFS='|' read -r job uses; do
    case "$uses" in
      ./.github/workflows/*)
        target="${uses#./.github/workflows/}"
        if [[ ! -f "$DIR/$target" ]]; then
          bad "missing-call" "$(basename "$f") job '$job' calls $uses, which does not exist"
        elif ! on_block "$DIR/$target" | grep -qE '^[[:space:]]+workflow_call:[[:space:]]*$'; then
          bad "not-callable" "$(basename "$f") job '$job' calls $uses, which declares no \`workflow_call:\`"
        fi
        ;;
    esac
  done < <(job_uses "$f")
done

if [[ "$VIOL" -gt 0 ]]; then
  echo "release gates: $VIOL violation(s) across $FILES workflow file(s)" >&2
  exit 1
fi

echo "release gates wired: $FILES workflow files, no \`release:\` trigger;${WIRED%;} (the reusable gate after publish with a required tag input)"
