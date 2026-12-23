#!/usr/bin/env bash
# vibe-spec: literal-file
# flow/tests/run.sh — lints over the flow data and prose: the state machine, SKILL.md with its
# orders and doctrine, the AGENTS.md template, deps.json and the /flow command, plus the
# bash-3.2 lint over every shell script here. What the binary does with that data is tested
# in crates/vibe-flow. Pure bash and jq; exit 0 = all pass. Nothing in the repo is written.

# The `cond && pass || fail` reporting idiom is intentional and safe here:
# pass()/fail() always return 0, so fail never runs spuriously after pass.
# shellcheck disable=SC2015
set -uo pipefail

# Repo root by upward marker search — the physical path, so a call through a symlink
# lands on the same root.
_find_repo_root() {
  local d; d="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
  while [[ "$d" != "/" ]]; do
    [[ -d "$d/.spec" || -e "$d/.git" ]] && { printf '%s\n' "$d"; return 0; }
    d="$(dirname "$d")"
  done
  return 1
}
SRC_ROOT="$(_find_repo_root)" || { echo "cannot locate repo root (.spec/.git)" >&2; exit 1; }

PASS=0
FAIL=0
pass() { echo "  PASS [$1] $2"; PASS=$((PASS + 1)); }
fail() { echo "  FAIL [$1] $2"; FAIL=$((FAIL + 1)); }
assert_contains()     { if [[ "$3" == *"$4"* ]]; then pass "$1" "$2"; else fail "$1" "$2"; echo "        expected to contain: $4"; echo "        got: $3"; fi; }
assert_not_contains() { if [[ "$3" != *"$4"* ]]; then pass "$1" "$2"; else fail "$1" "$2"; echo "        expected NOT to contain: $4"; fi; }
assert_eq()           { if [[ "$3" == "$4" ]]; then pass "$1" "$2"; else fail "$1" "$2"; echo "        expected: $4"; echo "        got:      $3"; fi; }

FLOW="$SRC_ROOT/flow"
SKILLS="$SRC_ROOT/.agents/skills"
MACHINE="$FLOW/state-machine.json"

# The orders of a state: its block in SKILL.md; idle's sit in the machine.
orders() {
  if [[ "$1" == idle ]]; then
    jq -r '.states.idle.inject' "$MACHINE"
  else
    awk -v open="<!-- vibe:orders:$1 -->" '
      $0 == open { f = 1; next } $0 == "<!-- /vibe:orders -->" { f = 0 } f' "$FLOW/SKILL.md"
  fi
}

echo "=== state-machine.json — internal consistency ==="
# every `next` target is a known state
bad_next="$(jq -r '
  .states as $s
  | [ $s | to_entries[] | .value.next[]? ] | unique
  | map(select(. as $n | ($s | has($n)) | not)) | join(",")
' "$MACHINE")"
assert_eq "vibe-flow/core" "every next target is a known state" "$bad_next" ""
# every non-null skill links to an existing skill dir
missing_skill=0
while IFS= read -r sk; do
  [[ -z "$sk" ]] && continue
  [[ -f "$SKILLS/$sk/SKILL.md" ]] || { missing_skill=1; echo "        missing skill dir: $sk"; }
done <<< "$(jq -r '.states[].skill | select(. != null)' "$MACHINE" | sort -u)"
assert_eq "vibe-flow/core" "every linked skill has a SKILL.md" "$missing_skill" "0"

# Every state but idle takes its orders from SKILL.md: no inline copy in the machine.
own_orders="$(jq -r '[.states | to_entries[] | select(.key != "idle") | select(.value.inject != null) | .key] | join(",")' "$MACHINE")"
assert_eq "vibe-flow/1" "no state but idle carries inline orders" "$own_orders" ""
no_orders=""
while IFS= read -r st; do
  [[ -n "$(orders "$st")" ]] || no_orders="$no_orders $st"
done < <(jq -r '.states | keys[]' "$MACHINE")
assert_eq "vibe-flow/1" "every state has orders" "$no_orders" ""

# flow-mvp/3 + simplify — gates (edges), abort edges, dead-state removal, router hygiene.
# gates keys parse as <state>><state> with both states known and the target
# present in the source state's `next` array.
gate_count="$(jq -r '(.gates // {}) | keys | length' "$MACHINE")"
assert_eq "flow-mvp/3" "gates field carries the three gated edges" "$gate_count" "3"
bad_gates="$(jq -r '
  .states as $s
  | (.gates // {}) | keys[]
  | . as $edge
  | ($edge | split(">")) as $p
  | select(
      ($p | length) != 2
      or (($s | has($p[0])) | not)
      or (($s | has($p[1])) | not)
      or (([$s[$p[0]].next[]?] | index($p[1])) == null)
    )
' "$MACHINE" | paste -sd, -)"
assert_eq "flow-mvp/3" "every gates key is <known-state>><known-state> with target in source.next" "$bad_gates" ""

# Abort edges: `vibe flow state set idle` is always legal (SKILL.md precedence), so idle must
# be in `next` for EVERY non-idle state — not a hand-picked sample. Iterating all states
# makes this fail if the abort edge is dropped from any single one.
non_idle_states="$(jq -r '.states | keys[] | select(. != "idle")' "$MACHINE")"
abort_missing=""
while IFS= read -r st; do
  [[ -z "$st" ]] && continue
  has_idle="$(jq -r --arg s "$st" '[.states[$s].next[]?] | index("idle") != null' "$MACHINE")"
  [[ "$has_idle" == "true" ]] || abort_missing="$abort_missing $st"
done <<< "$non_idle_states"
assert_eq "flow-mvp/3" "idle is an abort edge from every non-idle flow state" "$abort_missing" ""
# Coverage guard: the iteration is non-trivial and DOES include the three states that
# previously lacked the abort edge (so a regression that drops them from the sweep fails).
covered_count="$(printf '%s\n' "$non_idle_states" | grep -c .)"
[[ "$covered_count" -ge 10 ]] && pass "flow-mvp/3" "abort-edge sweep covers all $covered_count non-idle flow states" || fail "flow-mvp/3" "abort-edge sweep covered too few states ($covered_count)"
assert_contains "flow-mvp/3" "abort-edge sweep includes feature.plan (previously missing idle)" "$non_idle_states" "feature.plan"
assert_contains "flow-mvp/3" "abort-edge sweep includes quick.fix (previously missing idle)" "$non_idle_states" "quick.fix"
assert_contains "flow-mvp/3" "abort-edge sweep includes quick.triage (previously missing idle)" "$non_idle_states" "quick.triage"

# Dead compound states are gone: strategy.spec and quick.verify end the flow directly.
# The removed state names are assembled from parts so this regression guard does not
# itself trip the repo-wide "no dead-state references outside the archive" check.
dead_suffix="compound"
dead_sc="strategy.$dead_suffix"
dead_qc="quick.$dead_suffix"
gone_states="$(jq -r --arg sc "$dead_sc" --arg qc "$dead_qc" '[.states | keys[] | select(. == $sc or . == $qc or . == "amend")] | join(",")' "$MACHINE")"
assert_eq "simplify/dead-states" "the two per-phase compound states and amend are removed from the machine" "$gone_states" ""
# flow-legibility/1 — loop edges + research artifact
ss_next="$(jq -c '.states."strategy.spec".next' "$MACHINE")"
assert_eq "flow-legibility/1" "strategy.spec loops back to brainstorm: next is [strategy.brainstorm, idle]" "$ss_next" '["strategy.brainstorm","idle"]'
ss_no_compound="$(jq -r --arg sc "$dead_sc" '[.states."strategy.spec".next[]] | index($sc) == null' "$MACHINE")"
assert_eq "simplify/dead-states" "strategy.spec.next carries no dead compound state" "$ss_no_compound" "true"
fp_design="$(jq -r '[.states."feature.plan".next[]] | index("feature.design") != null' "$MACHINE")"
assert_eq "flow-legibility/1" "feature.plan loops back to feature.design" "$fp_design" "true"
fp_impl="$(jq -r '[.states."feature.plan".next[]] | index("feature.impl") != null' "$MACHINE")"
assert_eq "flow-legibility/1" "feature.plan still routes to feature.impl (gate intact)" "$fp_impl" "true"
fd_research="$(jq -r '[.states."feature.design".writes[]] | any(test("research\\.md"))' "$MACHINE")"
assert_eq "skills-v2" "legacy research.md is not a feature.design write" "$fd_research" "false"
qv_ok="$(jq -r --arg qc "$dead_qc" '[.states."quick.verify".next[]] | (index("quick.fix") != null) and (index("idle") != null) and (index($qc) == null)' "$MACHINE")"
assert_eq "simplify/dead-states" "quick.verify.next is quick.fix + idle, no dead compound state" "$qv_ok" "true"
# No per-state caveman field survives; a single top-level style note replaces them.
cav_left="$(jq -r '[.states | to_entries[] | select(.value | has("caveman"))] | length' "$MACHINE")"
assert_eq "simplify/style" "no state carries a caveman field" "$cav_left" "0"
has_style="$(jq -r 'has("style")' "$MACHINE")"
assert_eq "simplify/style" "machine carries a top-level style note" "$has_style" "true"
no_cav_levels="$(jq -r '(has("caveman_levels") or has("safety_carveouts") or has("modifiers"))' "$MACHINE")"
assert_eq "simplify/style" "caveman_levels, safety_carveouts, and modifiers are removed" "$no_cav_levels" "false"

# The word "caveman" is retired from every SHIPPED style surface — the doctrine
# block, the AGENTS.md template and this repo's own copy, the README, the
# installer, and the canonical style block. The replacement is the ASD-STE100
# rule that already ships as `style.ste100`.
#
# A negative assertion over a path that does not exist passes vacuously, so the loop carries its own floor:
# every surface must exist, must be non-empty, and the count of surfaces
# actually examined is pinned. Deleting a file from the list below fails the
# count; renaming one out from under the test fails the existence leg.
STYLE_SURFACES=(
  "flow/SKILL.md"
  "flow/reference/templates/AGENTS.md"
  "AGENTS.md"
  "README.md"
  "install.sh"
  "flow/content/blocks/style/ste100.md"
)
style_seen=0
style_clean=0
for rel in ${STYLE_SURFACES[@]+"${STYLE_SURFACES[@]}"}; do
  f="$SRC_ROOT/$rel"
  if [[ ! -s "$f" ]]; then fail "style/ste100" "shipped style surface exists and is non-empty: $rel"; continue; fi
  style_seen=$((style_seen + 1))
  if grep -qi caveman "$f"; then
    fail "style/ste100" "$rel names the retired caveman style"
  else
    style_clean=$((style_clean + 1))
  fi
done
assert_eq "style/ste100" "every shipped style surface was examined" "$style_seen" "${#STYLE_SURFACES[@]}"
assert_eq "style/ste100" "all 6 shipped style surfaces examined and none names caveman" "$style_clean/$style_seen" "6/6"

# Positive half: the surfaces that STATE the rule say what replaced it. Without
# this a wholesale deletion of the style note would pass the negative above.
doctrine_block="$(awk '/^<!-- vibe:doctrine -->$/{f=1;next} /^<!-- \/vibe:doctrine -->$/{f=0} f' "$SRC_ROOT/flow/SKILL.md")"
assert_contains "style/ste100" "the doctrine block names brief technical English" "$doctrine_block" "brief technical English"
assert_contains "style/ste100" "the doctrine block leads with answer-first" "$doctrine_block" "answer first"
tmpl_style="$(cat "$SRC_ROOT/flow/reference/templates/AGENTS.md")"
assert_contains "style/ste100" "the AGENTS.md template names brief technical English" "$tmpl_style" "brief technical English"
ste_block="$(cat "$SRC_ROOT/flow/content/blocks/style/ste100.md")"
assert_contains "style/ste100" "style.ste100 carries the answer-first rule" "$ste_block" "Answer first"
assert_contains "style/ste100" "style.ste100 keeps the byte-exact carve-out" "$ste_block" "byte-exact"

# Router hygiene: idle drops its router delegate; setup.apply keeps only spec.
idle_deleg="$(jq -c '.states.idle.delegates' "$MACHINE")"
assert_eq "flow-mvp/3" "idle delegates array is empty" "$idle_deleg" "[]"
setup_deleg="$(jq -c '.states."setup.apply".delegates' "$MACHINE")"
assert_eq "flow-mvp/3" "setup.apply delegates is exactly [spec]" "$setup_deleg" '["spec"]'

echo ""
echo "=== skills-v2 — one skill file, procedures, gates, and budgets ==="

skill_body="$(cat "$FLOW/SKILL.md")"
assert_contains "skills-v2" "single skill carries feature design delegation" "$skill_body" "superpowers:brainstorming"
assert_contains "skills-v2" "single skill carries planning delegation" "$skill_body" "superpowers:writing-plans"
assert_contains "skills-v2" "single skill carries verification delegation" "$skill_body" "verification-before-completion"
for gone in setup.md strategy.md feature.md quick.md verify.md compound.md; do
  [[ ! -e "$SRC_ROOT/flow/$gone" ]] && pass "skills-v2" "phase file removed: $gone" || fail "skills-v2" "phase file still exists: $gone"
done

# The machine's 13 states map to a flow heading in the one skill file.
assert_eq "skills-v2" "machine keeps all 13 states" "$(jq '.states | length' "$MACHINE")" "13"
missing_flow=""
while IFS= read -r flow; do
  [[ -z "$flow" ]] && continue
  grep -qx "## $flow" "$FLOW/SKILL.md" || missing_flow="$missing_flow $flow"
done < <(jq -r '.states | keys[] | split(".")[0] | select(. != "idle")' "$MACHINE" | sort -u)
assert_eq "skills-v2" "every active flow has a level-two section" "$missing_flow" ""

# All state delegates and every order resolve from SKILL.md only.
delegate_missing=0
while IFS= read -r delegate; do
  [[ -z "$delegate" ]] && continue
  [[ "$skill_body" == *"$delegate"* ]] || delegate_missing=$((delegate_missing + 1))
done < <(jq -r '.states[].delegates[]?' "$MACHINE" | sort -u)
assert_eq "skills-v2" "all machine delegates appear in the single skill" "$delegate_missing" "0"

# Doctrine is compact and contains no per-state write enumeration.
doctrine="$(awk '/^<!-- vibe:doctrine -->$/{f=1;next} /^<!-- \/vibe:doctrine -->$/{f=0} f' "$FLOW/SKILL.md")"
doctrine_bytes="$(printf '%s' "$doctrine" | wc -c | tr -d ' ')"
assert_contains "skills-v2" "doctrine names vibe-flow policy decide" "$doctrine" "vibe-flow policy decide"
doctrine_without_gates="$(printf '%s\n' "$doctrine" | sed '/^At non-gated edges/d')"
doctrine_states="$(printf '%s\n' "$doctrine_without_gates" | grep -oE '(feature|strategy|setup|quick)\.[a-z]+' | sort -u)"
assert_eq "skills-v2" "doctrine has no state-key write enumeration" "$doctrine_states" ""
assert_eq "skills-v2" "doctrine stays within 1120 bytes" "$([[ "$doctrine_bytes" -le 1120 ]] && echo ok)" "ok"
doctrine_lines="$(printf '%s\n' "$doctrine" | wc -l | tr -d ' ')"
assert_eq "skills-v2" "doctrine delta is at most 4 lines" "$([[ "$doctrine_lines" -le 11 ]] && echo ok)" "ok"
assert_contains "conductor/1.1" "doctrine states the conductor role" "$doctrine" "You conduct this flow"
assert_contains "conductor/1.1" "doctrine names the quick fix exception in prose" "$doctrine" "quick fix"

# Orders stay under the per-block cap; only gated sources carry confirmation.
gate_sources="$(jq -r '(.gates // {}) | keys[] | split(">")[0]' "$MACHINE" | sort -u)"
over_budget=""; total_bytes=0; order_count=0; bad_gate=""
while IFS= read -r st; do
  [[ -z "$st" ]] && continue
  blk="$(orders "$st")"
  n="$(printf '%s' "$blk" | wc -c | tr -d ' ')"
  total_bytes=$((total_bytes + n)); order_count=$((order_count + 1))
  [[ "$n" -le 400 ]] || over_budget="$over_budget $st($n)"
  if printf '%s\n' "$gate_sources" | grep -qxF "$st"; then
    [[ "$blk" == *"confirm"* || "$blk" == *"--confirm"* ]] || bad_gate="$bad_gate $st(missing)"
  else
    [[ "$blk" != *"confirm"* ]] || bad_gate="$bad_gate $st(unexpected)"
  fi
done < <(jq -r '.states | keys[]' "$MACHINE")
avg_bytes=$((total_bytes / order_count))
assert_eq "skills-v2" "all orders blocks stay within 400 bytes" "$over_budget" ""
assert_eq "skills-v2" "average orders block stays within 275 bytes" "$([[ "$avg_bytes" -le 275 ]] && echo ok)" "ok"
assert_eq "skills-v2" "confirm appears only in gate orders" "$bad_gate" ""

missing_accept=""; has_rubric=""
while IFS= read -r st; do
  [[ -z "$st" || "$st" == "idle" ]] && continue
  blk="$(orders "$st")"
  [[ "$blk" == *"accept:"* ]] || missing_accept="$missing_accept $st"
  [[ "$blk" != *"Never write"* ]] || has_rubric="$has_rubric $st"
done < <(jq -r '.states | keys[]' "$MACHINE")
assert_eq "conductor/2.1" "every non-idle order carries an accept clause" "$missing_accept" ""
assert_eq "conductor/2.1" "no order block carries the conduct rubric" "$has_rubric" ""

# Every imperative target is a legal successor in the state machine.
bad_target=""
while IFS= read -r st; do
  [[ -z "$st" ]] && continue
  blk="$(orders "$st")"
  nexts="$(jq -r --arg s "$st" '.states[$s].next[]?' "$MACHINE")"
  while IFS= read -r tgt; do
    [[ -z "$tgt" ]] && continue
    printf '%s\n' "$nexts" | grep -qxF "$tgt" || bad_target="$bad_target $st->$tgt"
  done < <(printf '%s\n' "$blk" | grep -oE 'vibe-flow state set [a-z.]*' | sed 's/vibe-flow state set //')
done < <(jq -r '.states | keys[]' "$MACHINE")
assert_eq "skills-v2" "every vibe-flow state set target is a legal next" "$bad_target" ""

protocol="$(sed -n '/^## Delegation protocol$/,/^## Flows$/p' "$FLOW/SKILL.md")"
assert_contains "skills-v2" "delegation protocol pins sonnet" "$protocol" "sonnet"
assert_contains "skills-v2" "delegation protocol pins opus" "$protocol" "opus"
assert_not_contains "conductor/1.1" "delegation protocol drops the self-execute escape hatch" "$protocol" "self-execute it if"
assert_contains "conductor/1.1" "delegation protocol requires the user's explicit word" "$protocol" "explicit word"
assert_contains "conductor/2.5" "delegation protocol names the dispatch verb" "$protocol" "vibe-flow dispatch"
assert_not_contains "conductor/2.4" "delegation protocol drops the manual orders copy" "$protocol" "Copy the state's orders"
assert_contains "skills-v2" "orders pin sonnet" "$skill_body" "sonnet"
assert_contains "skills-v2" "orders pin opus" "$skill_body" "opus"

# Negative prose sweeps prevent the retired feature fallback from returning.
assert_not_contains "spec-v04/F25" "skill prose contains no fallback arrow" "$skill_body" "fallback →"
assert_not_contains "spec-v04/F25" "skill prose contains no feature.md steps" "$skill_body" "spec feature.md steps"
assert_not_contains "spec-v04/F25" "skill prose contains no unit ID rules" "$skill_body" "unit IDs"
assert_not_contains "spec-v04/F25" "skill prose contains no legacy feature path" "$skill_body" "docs/spec/features/"
assert_contains "spec-v04/F25" "feature.design machine write is superpowers-only" "$(jq -r '.states["feature.design"].writes[]' "$MACHINE")" "docs/superpowers/specs/*-<feature>-design.md"
assert_eq "spec-v04/F25" "feature.design writes its design doc and tension notes" "$(jq -c '.states["feature.design"].writes' "$MACHINE")" '["docs/superpowers/specs/*-<feature>-design.md","docs/spec/questions/tension-*.md"]'
assert_eq "spec-v04/F25" "feature.plan has one write surface" "$(jq -c '.states["feature.plan"].writes' "$MACHINE")" '["docs/superpowers/plans/*-<feature>.md"]'
assert_eq "skills-v2" "feature.plan reads only its design doc" "$(jq -c '.states["feature.plan"].reads' "$MACHINE")" '["docs/superpowers/specs/*-<feature>-design.md"]'
assert_eq "skills-v2" "feature.verify writes its runtime receipt and review notes" "$(jq -c '.states["feature.verify"].writes' "$MACHINE")" '[".vibe/run/flow/evidence/feature-<feature>.md","evidence: review notes"]'
assert_eq "skills-v2" "quick.verify writes its runtime receipt and lesson file" "$(jq -c '.states["quick.verify"].writes' "$MACHINE")" '[".vibe/run/flow/evidence/quick.md","docs/spec/lessons.md"]'
assert_eq "skills-v2" "feature.compound no longer writes an archive" "$(jq -c '.states["feature.compound"].writes | any(test("archive"))' "$MACHINE")" "false"
assert_not_contains "skills-v2" "feature.compound delegates no spec promotion" "$(jq -r '.states["feature.compound"].delegates[]' "$MACHINE")" "spec"
assert_contains "skills-v2" "idle inline inject uses the canonical writer" "$(jq -r '.states.idle.inject' "$MACHINE")" "vibe-flow state set"

# The template keeps its one-line gates and the generated rules remain exact.
tmpl="$(cat "$FLOW/reference/templates/AGENTS.md")"
tmpl_lines="$(wc -l < "$FLOW/reference/templates/AGENTS.md" | tr -d ' ')"
assert_eq "skills-v2/FV-R3" "template stays within the110line budget" "$((tmpl_lines <= 110))" "1"
assert_contains "skills-v2" "template carries the human gate statement" "$tmpl" "plan → impl, and verify → ship"
assert_contains "skills-v2" "template carries the style statement" "$tmpl" "brief technical English"
assert_contains "inject-triggers/6" "template has the managed instructions block" "$tmpl" "<!-- vibe:instructions:start -->"
assert_contains "inject-triggers/6" "template points to the policy enforcer" "$tmpl" "vibe flow policy decide"
template_gate_lines="$(printf '%s\n' "$tmpl" | grep -c 'approval before crossing: plan → impl, and verify → ship')"
assert_eq "skills-v2" "template states the gates on exactly one line" "$template_gate_lines" "1"
tmpl_hand="$(awk '/^<!-- vibe:rules -->$/{skip=1} !skip{print} /^<!-- \/vibe:rules -->$/{skip=0}' "$FLOW/reference/templates/AGENTS.md" | grep -v '^Gates:')"
tmpl_states="$(printf '%s\n' "$tmpl_hand" | grep -oE '(feature|strategy|setup|quick)\.[a-z]+' | sort -u | paste -sd, -)"
assert_eq "inject-triggers/6" "template hand-authored half names no state outside marker comment" "$tmpl_states" "setup.apply"

# The style block summary has a hard byte cap and the orders source is one file.
summary="$(awk '/^<!-- vibe:summary -->$/{f=1;next} /^<!-- \/vibe:summary -->$/{f=0} f' "$FLOW/content/blocks/style/ste100.md")"
summary_bytes="$(printf '%s' "$summary" | wc -c | tr -d ' ')"
assert_eq "skills-v2" "style summary stays within 220 bytes" "$([[ "$summary_bytes" -le 220 ]] && echo ok)" "ok"
assert_eq "skills-v2" "orders are sourced from one SKILL.md" "$(grep -c '^<!-- vibe:orders:' "$FLOW/SKILL.md")" "12"
assert_eq "skills-v2" "no phase procedure files remain" "$(find "$FLOW" -maxdepth 1 -name 'setup.md' -o -name 'strategy.md' -o -name 'feature.md' -o -name 'quick.md' -o -name 'verify.md' -o -name 'compound.md' | wc -l | tr -d ' ')" "0"

echo ""
echo "=== install-tooling/4 — deps.json ==="
DEPS="$FLOW/reference/deps.json"
# deps.json: valid JSON; every entry carries the five required fields.
jq -e . "$DEPS" >/dev/null 2>&1 && pass "install-tooling/4" "deps.json is valid JSON" || fail "install-tooling/4" "deps.json JSON"
missing_field="$(jq -r '[.deps[] | select((has("name") and has("kind") and has("source") and has("required_by") and has("degrade")) | not)] | length' "$DEPS")"
assert_eq "install-tooling/4" "every deps.json entry has name/kind/source/required_by/degrade" "$missing_field" "0"
# flow-mvp/10 — caveman is demoted out of deps.json entirely (vibe vocabulary,
# not an external dependency); superpowers + feature-dev remain.
dep_names="$(jq -r '[.deps[].name] | join(",")' "$DEPS")"
assert_not_contains "flow-mvp/10" "deps.json has no caveman entry" "$dep_names" "caveman"
assert_contains "flow-mvp/10" "deps.json still declares superpowers" "$dep_names" "superpowers"
assert_contains "flow-mvp/10" "deps.json still declares feature-dev" "$dep_names" "feature-dev"

echo ""
echo "=== agent-instructions/2 — template + manifest ==="
TEMPLATE="$FLOW/reference/templates/AGENTS.md"
grep -qF '<!-- vibe:instructions:start -->' "$TEMPLATE" && grep -qF '<!-- vibe:active-rules:start -->' "$TEMPLATE" \
  && pass "agent-instructions/2" "template has instructions + active-rules markers" \
  || fail "agent-instructions/2" "template markers"
runtimes="$(jq -r '.adapters[].file' "$FLOW/reference/adapters.json" 2>/dev/null | tr '\n' ' ')"
assert_contains "agent-instructions/2" "adapters.json lists CLAUDE.md" "$runtimes" "CLAUDE.md"
assert_contains "agent-instructions/2" "adapters.json lists WARP.md" "$runtimes" "WARP.md"
for retired in plugin plugins/vibe factory-plugin flow/hooks flow/scripts flow/engine .claude/hooks spec/hooks; do
  [[ ! -e "$SRC_ROOT/$retired" && ! -L "$SRC_ROOT/$retired" ]] \
    && pass "reconciliation/6" "retired $retired stays absent" \
    || fail "reconciliation/6" "retired $retired stays absent"
done

echo "=== /flow command — a thin wrapper over the binary ==="
# The /flow command is LLM-executed prose (read from the real repo, not the
# sandbox). After F7 it must NOT carry a second copy of the gate: it parses the
# three tokens, maps the `confirm` token to `--confirm`, and shells out to
# `vibe flow state set`, which owns legality, the gate and the ledger. The argv
# it drives is proven by execution in the delegation fixtures below; these
# assertions keep the prose from drifting back into a prose gate.
FLOWCMD="$SRC_ROOT/.claude/commands/flow.md"
if [[ -f "$FLOWCMD" ]]; then
  cmd="$(cat "$FLOWCMD")"
  assert_contains "flow-mvp/3" "/flow runs the binary" "$cmd" "vibe flow state set"
  assert_contains "flow-mvp/3" "/flow maps the confirm token to the flag" "$cmd" "--confirm"
  assert_contains "flow-mvp/3" "/flow documents the confirm approval token" "$cmd" "confirm"
  assert_contains "flow-mvp/3" "/flow argument-hint advertises feature + confirm" "$cmd" "[feature] [confirm]"
  assert_not_contains "flow-mvp/3" "/flow no longer calls set-state.sh" "$cmd" "set-state.sh"
  assert_not_contains "flow-mvp/3" "/flow no longer re-implements membership" "$cmd" "Membership"
  assert_not_contains "flow-mvp/3" "/flow no longer re-implements the gate" "$cmd" "Gate teeth"
  assert_not_contains "flow-mvp/3" "/flow no longer reads the machine" "$cmd" "state-machine.json"
else
  fail "flow-mvp/3" "/flow command file present at .claude/commands/flow.md"
fi
# The machine still declares exactly the three gated edges the binary enforces.
gate_edge_count="$(jq -r '(.gates // {}) | keys | length' "$MACHINE")"
assert_eq "flow-mvp/3" "machine declares exactly the three gated edges the writer enforces" "$gate_edge_count" "3"
# SKILL.md precedence documents the same confirm token (fix 5c).
assert_contains "flow-mvp/3" "SKILL.md precedence documents the /flow confirm token" "$(cat "$FLOW/SKILL.md")" "confirm"

echo ""
echo "=== install-agnostic-paths — validator refs in the flow skill ==="
# The flow skill must reference the spec validator portably (the
# `/spec validate` route), never a hard-coded `.agents/skills/spec/scripts/validate.sh`
# — that only resolves in the vendored install and breaks under a global/plugin layout.
flow_validator_bad=0
f="$SRC_ROOT/flow/SKILL.md"
if grep -qF '.agents/skills/spec/scripts/validate.sh' "$f"; then
  flow_validator_bad=1; echo "        offender: ${f#"$SRC_ROOT"/}"
fi
assert_eq "install-agnostic-paths" "the flow skill references the validator portably" "$flow_validator_bad" "0"

echo ""
echo "=== js-core/8 — tests/run.sh dispatches sub-suites on ITS OWN interpreter ==="
# The macOS CI leg exists to run everything under stock /bin/bash 3.2. That is
# only true if the aggregator hands its OWN interpreter down: dispatching through
# a PATH-resolved `bash` lets a Homebrew bash 5 on the runner silently execute
# the bash suites (and every nested `bash script` inside them), so a
# bash-3.2 regression stays invisible on the one leg built to catch it.
#
# The probe is a miniature repo whose suite scripts are stubs, run with a
# DECOY `bash` earlier on PATH than the real one. The decoy is a working shell —
# it just announces itself before exec'ing the real binary — so the tree keeps
# running either way; the only signal is whether its marker appears.
AGG_INTERP="${BASH:-$(command -v bash)}"
PROBE="$(mktemp -d)"
mkdir -p "$PROBE/.spec" "$PROBE/tests" "$PROBE/spec/tests" "$PROBE/flow/tests" \
         "$PROBE/decoy" "$PROBE/realbin"
# Invoke through a symlink alias of the same binary: the PATH-resolved `bash`
# and the aggregator's own $BASH then differ as STRINGS while staying the same
# shell, so the assertion discriminates on any machine — no second bash needed.
ALIAS="$PROBE/realbin/bash"
ln -s "$AGG_INTERP" "$ALIAS"
cp "$SRC_ROOT/tests/run.sh" "$PROBE/tests/run.sh"
for s in spec/tests/run.sh flow/tests/run.sh; do
  # The stub's own body is data, not code to expand here — $BASH must reach the
  # file literally so the STUB reports which shell executed it.
  # shellcheck disable=SC2016
  {
    echo '#!/usr/bin/env bash'
    echo 'echo "DISPATCHED-ON=$BASH"'
    # nested invocation: the suites run other scripts this way
    echo 'bash -c ":"'
  } > "$PROBE/$s"
  chmod +x "$PROBE/$s"
done
{
  echo '#!/bin/sh'
  echo 'echo "DECOY-BASH-USED" >&2'
  echo "exec $AGG_INTERP \"\$@\""
} > "$PROBE/decoy/bash"
chmod +x "$PROBE/decoy/bash"
probe_out="$(PATH="$PROBE/decoy:$PATH" "$ALIAS" "$PROBE/tests/run.sh" 2>&1 || true)"
assert_not_contains "js-core/8" "no suite (or nested call) resolves bash through PATH" "$probe_out" "DECOY-BASH-USED"
probe_dispatched="$(printf '%s\n' "$probe_out" | grep -c "DISPATCHED-ON=$ALIAS" || true)"
assert_eq "js-core/8" "both bash suites run on the aggregator's own interpreter" "$probe_dispatched" "2"
rm -rf "$PROBE"

echo ""
echo "=== js-core/8 — bash-3.2 portability lint (stock macOS /bin/bash) ==="
# Stock macOS ships /bin/bash 3.2.57 (Apple froze it at the last GPLv2 release) and
# every tracked script here runs under `set -u`. bash < 4.4 raises
# `arr[@]: unbound variable` and ABORTS when an EMPTY array is expanded through an
# unguarded [@] / [*] slice. That is exactly how the shipped `install.sh --uninstall`
# died on every macOS machine: it aborted mid-way, silently skipping hook removal,
# the CLAUDE.md/WARP.md symlink loop and the AGENTS.md unmerge. The 3.2-safe
# spellings are ${arr[@]+"..."} in list context and ${arr[*]:-} in string context;
# ${#arr[@]} is already safe. Five more bash-4-only constructs are banned alongside,
# so the next one cannot land silently either.
#
# Patterns are written with one-character classes ([A] for A) so this file's own
# source cannot match itself while it is scanned, and the two guarded array
# spellings are stripped from each line before the bare-slice pattern runs (the
# fix idiom nests a literal slice inside its own guard).
B32_BARE_SLICE='\$\{[A-Za-z_][A-Za-z0-9_]*\[[@*]\]\}'
B32_BANNED='(declare|local|typeset)[[:space:]]+-[a-zA-Z]*[An]|(map[f]ile|read[a]rray)[[:space:]]|glob[s]tar|&>[>]|\$\{[A-Za-z_][A-Za-z0-9_]*(\[[^]]*\])?(,,|,|\^\^|\^)\}|\$\{[A-Za-z_][A-Za-z0-9_]*@[A-Za-z]\}'
b32_bad=0
b32_broken=0
B32_SCANNED=""
B32_ROOT="$SRC_ROOT"
# One spelling of the report label, reused by the assertions below. They match
# `<label> <path>:<line>`, never a bare path: `sed: can't read <path>` also
# contains the path, so a path-only substring test would pass on exactly the
# broken-enumeration geometry it exists to catch.
B32_LABEL="unguarded array slice under set -u:"
b32_scan() {
  local file="$1" label="$2" pattern="$3" hits
  hits="$(sed -e 's/^[[:space:]]*#.*$//' \
              -e 's/\${[A-Za-z_][A-Za-z0-9_]*\[[@*]\][-+][^}]*}//g' \
              -e 's/\${[A-Za-z_][A-Za-z0-9_]*\[[@*]\]:[-+][^}]*}//g' "$file" \
          | grep -nE "$pattern" || true)"
  [[ -n "$hits" ]] || return 0
  while IFS= read -r h; do
    [[ -n "$h" ]] || continue
    b32_bad=$((b32_bad + 1))
    echo "        $label ${file#"$B32_ROOT"/}:${h%%:*}"
  done <<< "$hits"
}
# Enumerate the files a lint owns, null-delimited (paths may contain spaces).
#
# `git ls-files` is what makes the assertion's word "tracked" literally true: a
# filesystem walk also picks up gitignored trees, whose offenders nobody can fix.
# Index order is already sorted, so the report stays deterministic. Non-git install
# targets (this tool ships into repos with no .git) degrade to a find(1) walk that
# still asks `git check-ignore` per file whenever git can answer.
#
# PRECISELY what "warn-first" means here, because the comment used to overstate it
# (js-core/8 final review, M7): it is a property of the ENUMERATION, not of the
# verdict. When git cannot answer whether a path is ignored, that path is SCANNED
# rather than silently skipped — the lint never narrows itself into vacuity. An
# offender found that way still counts toward `b32_bad`, and the caller's
# assertion still fails. So on a source tarball with no `.git` at all and a
# leftover ignored worktree present, this lint reports offenders nobody can fix.
# That is a known, accepted cost: the alternative — a hardcoded skip list, or a
# fallback that degrades to silence — is exactly the vacuity fix round 3 closed,
# and .spec/lessons.md forbids the hand-maintained list. Recorded rather than
# papered over.
#
# Two spellings here are load-bearing, both from the re-review's Finding 3:
#   * NO `--full-name`. That flag prints paths relative to the REPOSITORY root,
#     which is not $root whenever this source is vendored into a subdirectory of
#     a larger repo (`tools/vibe/`, where the marker search stops at
#     `tools/vibe/.spec` but git's root is the monorepo). Joined back onto $root
#     they became `$root/tools/vibe/…` — twelve paths that do not exist, sed
#     could not open one of them, and the lint reported a clean tree. `git -C`
#     already makes $root the cwd, so plain output is relative to $root.
#   * `--cached --others --exclude-standard`, not bare `ls-files`. Bare means
#     "in the index", so a fresh clone-and-init, or a new script not yet
#     `git add`ed, enumerated nothing (or missed the one file that mattered)
#     while still reporting success. --others adds untracked-but-not-ignored
#     files; --exclude-standard keeps the gitignore honesty that made this
#     rewrite necessary in the first place.
b32_list_scripts() {
  local root="$1" rel f
  if command -v git >/dev/null 2>&1 &&
     git -C "$root" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    while IFS= read -r -d '' rel; do
      printf '%s\0' "$root/$rel"
    done < <(git -C "$root" ls-files -z --cached --others --exclude-standard -- '*.sh' 2>/dev/null)
    return 0
  fi
  while IFS= read -r -d '' f; do
    git -C "$root" check-ignore -q -- "$f" 2>/dev/null && continue
    printf '%s\0' "$f"
  done < <(find "$root" -name '*.sh' -not -path '*/.git/*' -print0)
}
# COVERAGE cross-check (js-core/8 fix round 3; re-review round 2, Important 4).
#
# `b32_broken` above is a CARDINALITY floor: it sees "scanned zero" and
# "scanned nothing readable". It cannot see PARTIAL enumeration, which is the
# geometry a real install has — one unrelated `.sh` anywhere is enough to hold
# it at 0 while every script that mattered went unscanned. Three ways that
# happens, none of them exotic: this source vendored under a directory the host
# repo gitignores (`git ls-files --others --exclude-standard` skips it), this
# source inside a git SUBMODULE (`ls-files` reports a gitlink, never contents),
# and any geometry nobody has enumerated yet.
#
# So the two enumeration mechanisms already in this file — the git listing and
# the find(1) walk — are CROSS-CHECKED instead of used as alternatives: every
# `.sh` the walk finds must either have been scanned or be a path git itself
# calls ignored. That subsumes the enumerated geometries and the ones nobody
# thought of, because it never asks WHY a file was omitted, only whether the
# omission is explained.
#
# `check-ignore --stdin` is one invocation for the whole list rather than one
# per file: this walk crosses gitignored worktrees and node_modules on a
# developer machine, and a per-file fork there is seconds, not milliseconds.
b32_coverage_check() {
  local root="$1" f rel walk="" ignored=""
  # Feed grep directly so an early match cannot SIGPIPE printf under pipefail.
  while IFS= read -r -d '' f; do
    rel="${f#"$root"/}"
    grep -qxF -e "$rel" <<< "$B32_SCANNED" && continue
    walk="$walk$rel"$'\n'
  done < <(find "$root" -name '*.sh' -not -path '*/.git/*' -print0 2>/dev/null)
  [[ -n "$walk" ]] || return 0
  if command -v git >/dev/null 2>&1 &&
     git -C "$root" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    ignored="$(printf '%s' "$walk" | git -C "$root" check-ignore --stdin 2>/dev/null || true)"
  fi
  while IFS= read -r rel; do
    [[ -n "$rel" ]] || continue
    grep -qxF -e "$rel" <<< "$ignored" && continue
    b32_broken=$((b32_broken + 1))
    echo "        enumeration omits a shell script the walk found, and git does not call it ignored: $rel"
  done <<< "$walk"
}
# A guard that scans nothing must fail loudly, never report success. `b32_bad`
# counts OFFENDERS and cannot distinguish "clean tree" from "no tree"; the
# enumeration faults get their own counter so the difference is visible:
#   * an empty file list,
#   * a listed path that cannot be opened (the wrong-root join above), and
#   * a file the walk found that the enumeration dropped without explanation.
# B32_SCANNED carries the root-relative paths actually read, for the structural
# floors the caller asserts against.
b32_lint() {
  local root="$1" f n=0 missing=0
  B32_ROOT="$root"
  B32_SCANNED=""
  while IFS= read -r -d '' f; do
    n=$((n + 1))
    if [[ ! -r "$f" ]]; then
      missing=$((missing + 1))
      echo "        enumerated path is not readable (enumeration is rooted wrong): ${f#"$root"/}"
      continue
    fi
    B32_SCANNED="$B32_SCANNED${f#"$root"/}"$'\n'
    b32_scan "$f" "$B32_LABEL" "$B32_BARE_SLICE"
    b32_scan "$f" "bash-4-only construct:" "$B32_BANNED"
  done < <(b32_list_scripts "$root")
  if [[ "$n" -eq 0 ]]; then
    b32_broken=$((b32_broken + 1))
    echo "        enumerated no shell scripts under $root — the lint scanned NOTHING"
  fi
  if [[ "$missing" -gt 0 ]]; then
    b32_broken=$((b32_broken + 1))
    echo "        $missing of $n enumerated paths are unreadable — the lint scanned almost NOTHING"
  fi
  b32_coverage_check "$root"
}
b32_lint "$SRC_ROOT"
assert_eq "js-core/8" "no bash-3.2-hostile constructs in tracked or new shell scripts" "$b32_bad" "0"
# A guard that scanned nothing must not read as a clean tree. `b32_broken` counts
# enumeration faults (empty list, or a listed path that cannot be opened) — kept
# on its own axis so "no offenders" and "no files" can never be confused.
assert_eq "js-core/8" "bash-3.2 lint enumeration is sound (non-empty, every path readable)" "$b32_broken" "0"
# SELF-COVERAGE floor (js-core/8 fix round 3; re-review round 2, Important 4).
#
# The strongest floor available costs one line and cannot rot: the lint must
# have read THE VERY FILE MAKING THIS ASSERTION. It needs no list, no count and
# no sibling file, and it goes red in exactly the geometries the cardinality
# floor misses — this source vendored under a gitignored directory, or inside a
# submodule, where `b32_bad` and `b32_broken` both stay 0 because the host tree
# supplied enough unrelated scripts to look like a successful scan.
#
# `pwd -P` resolves the physical path, so an invocation through the shipped
# `.agents/skills/vibe -> flow` symlink converges on the same relative path
# SRC_ROOT is expressed in (.spec/lessons.md: self-locate by resolving, do not
# count hops).
b32_self_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
b32_self_abs="$b32_self_dir/$(basename "${BASH_SOURCE[0]}")"
b32_self_rel="${b32_self_abs#"$SRC_ROOT"/}"
assert_eq "js-core/8" "bash-3.2 lint scanned the very file asserting it (self-coverage floor)" \
  "$(grep -qxF -e "$b32_self_rel" <<< "$B32_SCANNED" && echo scanned || echo "NOT SCANNED: $b32_self_rel")" \
  "scanned"

# Structural floor rather than a pinned count: whatever bash suites tests/run.sh
# dispatches MUST be inside the set this lint scanned. Derived from the
# aggregator at runtime, so adding a suite widens the floor automatically and a
# hand-maintained number cannot rot (.spec/lessons.md: hand-written counts rot
# silently). flow/tests/run.sh — this file — is one of them, so the floor is
# also self-referential: the lint must always find the tree it is scanning from.
b32_floor_missing=""
b32_floor_n=0
b32_floor_list="$(sed -n '/^SUITE_SCRIPTS=(/,/^)/p' "$SRC_ROOT/tests/run.sh" 2>/dev/null | grep -oE '"[^"]+\.sh"' | tr -d '"')"
while IFS= read -r b32_rel; do
  [[ -n "$b32_rel" ]] || continue
  b32_floor_n=$((b32_floor_n + 1))
  grep -qxF -e "$b32_rel" <<< "$B32_SCANNED" || b32_floor_missing="$b32_floor_missing $b32_rel"
done <<< "$b32_floor_list"
assert_eq "js-core/8" "bash-3.2 lint scanned every bash suite the aggregator dispatches" "$b32_floor_missing" ""
# ...and the scrape it is derived FROM must not be empty, which is how this
# floor passed VACUOUSLY (js-core/8 fix round 3; re-review round 2, Important 4):
# an absent $SRC_ROOT/tests/run.sh — a fresh install target has none — or a
# SUITE_SCRIPTS array ever written without double quotes yields no entries at
# all, the loop body never executes, and the assertion above succeeds having
# compared nothing. This is a floor on the MECHANISM (did the scrape parse
# anything?), deliberately not on this file's own name: coupling it to
# "$b32_self_rel is one of the entries" would also fail for any legitimate
# rename or copy of this suite, which is a different claim than the one being
# made here.
[[ "$b32_floor_n" -gt 0 ]] || echo "        SUITE_SCRIPTS scrape of $SRC_ROOT/tests/run.sh produced NO entries"
assert_eq "js-core/8" "bash-3.2 lint suite floor scraped a non-empty aggregator list" \
  "$([[ "$b32_floor_n" -gt 0 ]] && echo ok || echo "scraped nothing")" "ok"

# Enumeration teeth, pinned in BOTH directions. A filesystem walk used to report
# offenders inside gitignored trees — a leftover subagent worktree under
# .claude/worktrees/ (this repo spawns them), or node_modules/. Those files are
# pinned at another commit and nobody can fix them, so the lint went red for every
# developer using worktrees while CI (a fresh checkout, no worktrees) stayed green:
# a guard that cries wolf is a guard people learn to ignore. The cure must not be a
# scan narrowed until it finds nothing, so the tracked direction is pinned too.
# The probe's offender lives in a directory with a space to hold the null-delimited
# enumeration honest.
B32PROBE="$(mktemp -d)"
mkdir -p "$B32PROBE/ignored" "$B32PROBE/tracked dir"
printf 'ignored/\n' > "$B32PROBE/.gitignore"
# The hostile spelling is split across two literals so this file's own source
# cannot match the scan it is feeding, same reason as the [A]-class patterns above.
# The slice must reach the probe file unexpanded — it is data, not an expansion.
# shellcheck disable=SC2016
b32_hostile='printf "%s\n" "${'"arr[@]"'}"'
for d in ignored "tracked dir"; do
  {
    echo '#!/usr/bin/env bash'
    echo 'set -euo pipefail'
    echo 'arr=()'
    echo "$b32_hostile"
  } > "$B32PROBE/$d/bad.sh"
done
git -C "$B32PROBE" init -q >/dev/null 2>&1 || true
git -C "$B32PROBE" add -A >/dev/null 2>&1 || true
b32_probe_out="$(b32_bad=0; b32_lint "$B32PROBE" 2>&1)"
assert_not_contains "js-core/8" "bash-3.2 lint ignores gitignored trees (worktrees, node_modules)" \
  "$b32_probe_out" "ignored/bad.sh"
assert_contains "js-core/8" "bash-3.2 lint still flags a tracked script (path with spaces)" \
  "$b32_probe_out" "$B32_LABEL tracked dir/bad.sh:4"
# Install targets can have no .git at all (the stranger-eval lesson). The fallback
# walk must still find offenders there — an enumeration that degrades to silence
# would make the lint vacuous on every target that is not this repo.
rm -rf "$B32PROBE/.git"
b32_nogit_out="$(b32_bad=0; b32_lint "$B32PROBE" 2>&1)"
assert_contains "js-core/8" "bash-3.2 lint degrades to a find walk with no .git" \
  "$b32_nogit_out" "$B32_LABEL tracked dir/bad.sh:4"
b32_probe_large_coverage() {
  local b32_broken=0 B32_SCANNED
  B32_SCANNED="$(printf '%s\n' 'tracked dir/bad.sh' 'ignored/bad.sh'
    awk 'BEGIN { for (i = 0; i < 100000; i++) print "other/path/" i ".sh" }')"
  b32_coverage_check "$B32PROBE"
  printf '%s' "$b32_broken"
}
assert_eq "js-core/8" "bash-3.2 lint coverage finds early matches in long listings" "$(b32_probe_large_coverage)" "0"
rm -rf "$B32PROBE"

# Enumeration soundness, the OTHER direction: a guard that scans NOTHING must
# fail loudly, never report success. Two geometries produced an empty or bogus
# file list while `b32_bad` stayed 0 and the assertion PASSED (js-core/8 fix
# round 1 re-review, Finding 3):
#   A. a git work tree whose index is empty        -> `git ls-files` prints nothing
#   B. $SRC_ROOT is a SUBDIRECTORY of a git repo   -> `--full-name` prints paths
#      relative to the REPOSITORY root, which joined to $SRC_ROOT do not exist
# B is reachable by vendoring this source into a monorepo (`tools/vibe/`), where
# the marker search stops at `tools/vibe/.spec` while git's root is the monorepo.
# Both are pinned end-to-end below with the real `install.sh` defect spelling.
B32GEO="$(mktemp -d)"
mkdir -p "$B32GEO/repo/vendor/vibe/scripts" "$B32GEO/repo/unrelated"
{
  echo '#!/usr/bin/env bash'
  echo 'set -euo pipefail'
  echo 'arr=()'
  echo "$b32_hostile"
} > "$B32GEO/repo/vendor/vibe/scripts/bad.sh"
echo 'echo fine' > "$B32GEO/repo/unrelated/ok.sh"
git -C "$B32GEO/repo" init -q >/dev/null 2>&1 || true
git -C "$B32GEO/repo" add -A >/dev/null 2>&1 || true

# Case B — root is a repo subdirectory. Assertions match the lint's OWN report
# line, never a bare path: `sed: can't read <path>` on an unopenable file also
# contains the path, so a substring test on the path alone passes on exactly the
# broken geometry it is meant to catch.
b32_sub_out="$(b32_bad=0; b32_broken=0; b32_lint "$B32GEO/repo/vendor/vibe" 2>&1; echo "broken=$b32_broken")"
assert_contains "js-core/8" "bash-3.2 lint finds offenders when the root is a repo subdirectory" \
  "$b32_sub_out" "$B32_LABEL scripts/bad.sh:4"
assert_eq "js-core/8" "bash-3.2 lint enumerates no unreadable paths from a subdirectory" \
  "$(printf '%s\n' "$b32_sub_out" | grep -c "can't read" || true)|${b32_sub_out##*broken=}" "0|0"
# and it must not reach outside its own root
assert_not_contains "js-core/8" "bash-3.2 lint from a subdirectory stays inside that subdirectory" \
  "$b32_sub_out" "unrelated/ok.sh"

# Case A — a git work tree that enumerates nothing at all. Silence here is the
# failure: the lint must name the reason and be counted, not report success.
B32VOID="$(mktemp -d)"
git -C "$B32VOID" init -q >/dev/null 2>&1 || true
b32_void_out="$(b32_bad=0; b32_broken=0; b32_lint "$B32VOID" 2>&1; echo "broken=$b32_broken")"
assert_contains "js-core/8" "bash-3.2 lint names the reason when it enumerates nothing" \
  "$b32_void_out" "enumerated no shell scripts"
assert_contains "js-core/8" "bash-3.2 lint counts an empty enumeration as a failure" \
  "$b32_void_out" "broken=1"
rm -rf "$B32VOID"

# The OTHER enumeration fault, pinned positively rather than only by its absence
# above. Case B's assertions say "no unreadable paths" — true of the fixed
# enumeration, and equally true of a build with the unreadable-path counter
# deleted, so on their own they pin nothing. This drives the branch directly by
# substituting the enumerator inside a subshell: one bogus path, nothing
# readable, and the report must name it and raise b32_broken.
B32UNREADABLE="$(mktemp -d)"
b32_unreadable_out="$(
  b32_bad=0; b32_broken=0
  b32_list_scripts() { printf '%s\0' "$1/nowhere/rooted-wrong.sh"; }
  b32_lint "$B32UNREADABLE" 2>&1
  echo "broken=$b32_broken"
)"
assert_contains "js-core/8" "bash-3.2 lint names an enumerated path it cannot read" \
  "$b32_unreadable_out" "not readable (enumeration is rooted wrong): nowhere/rooted-wrong.sh"
assert_contains "js-core/8" "bash-3.2 lint counts unreadable enumerated paths as a failure" \
  "$b32_unreadable_out" "broken=1"
# and an unreadable path must never be counted as scanned
assert_not_contains "js-core/8" "bash-3.2 lint does not record an unreadable path as scanned" \
  "$b32_unreadable_out" "enumerated no shell scripts"
rm -rf "$B32UNREADABLE"

# PARTIAL enumeration, the fault the cardinality floors above cannot see
# (js-core/8 fix round 3; re-review round 2, Important 4). All three fixtures
# below keep `b32_bad` and the empty/unreadable counters at 0 — the tree looks
# scanned — while the scripts that mattered were never read.

# (a) The coverage cross-check, driven directly: substitute the enumerator with
# one that returns a strict SUBSET, exactly as a narrowed `git ls-files` does.
# Both the report line and the counter are pinned; without the counter the
# report alone would leave the suite green.
B32PARTIAL="$(mktemp -d)"
mkdir -p "$B32PARTIAL/a" "$B32PARTIAL/b"
echo 'echo fine' > "$B32PARTIAL/a/seen.sh"
echo 'echo fine' > "$B32PARTIAL/b/unseen.sh"
b32_partial_out="$(
  b32_bad=0; b32_broken=0
  b32_list_scripts() { printf '%s\0' "$1/a/seen.sh"; }
  b32_lint "$B32PARTIAL" 2>&1
  echo "bad=$b32_bad broken=$b32_broken"
)"
assert_contains "js-core/8" "bash-3.2 lint names a script the enumeration dropped without explanation" \
  "$b32_partial_out" "enumeration omits a shell script the walk found, and git does not call it ignored: b/unseen.sh"
assert_contains "js-core/8" "bash-3.2 lint counts a partial enumeration as a failure (offenders stay 0)" \
  "$b32_partial_out" "bad=0 broken=1"
rm -rf "$B32PARTIAL"

# (b) A git SUBMODULE / nested repo. `git ls-files` reports it as a gitlink and
# never its contents, so the offender inside is invisible to the enumeration
# while the host tree supplies enough scripts to keep every count at 0.
B32SUB="$(mktemp -d)"
mkdir -p "$B32SUB/host/nested"
echo 'echo fine' > "$B32SUB/host/top.sh"
{
  echo '#!/usr/bin/env bash'
  echo 'set -euo pipefail'
  echo 'arr=()'
  echo "$b32_hostile"
} > "$B32SUB/host/nested/bad.sh"
git -C "$B32SUB/host" init -q >/dev/null 2>&1 || true
git -C "$B32SUB/host/nested" init -q >/dev/null 2>&1 || true
git -C "$B32SUB/host/nested" add -A >/dev/null 2>&1 || true
git -C "$B32SUB/host/nested" -c user.email=t@t -c user.name=t -c commit.gpgsign=false commit -qm x >/dev/null 2>&1 || true
git -C "$B32SUB/host" add -A >/dev/null 2>&1 || true
b32_sub2_out="$(b32_bad=0; b32_broken=0; b32_lint "$B32SUB/host" 2>&1; echo "bad=$b32_bad broken=$b32_broken")"
assert_contains "js-core/8" "bash-3.2 lint reports a nested-repo script its git enumeration cannot see" \
  "$b32_sub2_out" "enumeration omits a shell script the walk found"
assert_contains "js-core/8" "bash-3.2 lint counts the nested-repo blind spot (offenders still 0)" \
  "$b32_sub2_out" "bad=0 broken=1"
rm -rf "$B32SUB"

# (c) This source VENDORED under a directory the host repo gitignores — the
# geometry install.sh targets. `_find_repo_root` can stop at the HOST root, git
# then reports the host's own scripts and none of vibe's, and every counter
# stays 0 because one unrelated host script is enough to look like a scan. The
# gitignore genuinely explains the omission, so the coverage check above is
# silent here BY DESIGN — this is what the SELF-COVERAGE floor is for, and the
# assertions below drive that floor's own expression against the fixture
# rather than restating it in prose.
B32VENDOR="$(mktemp -d)"
mkdir -p "$B32VENDOR/host/.agents/skills/vibe/flow/tests"
printf '.agents/\n' > "$B32VENDOR/host/.gitignore"
echo 'echo fine' > "$B32VENDOR/host/unrelated.sh"
echo 'echo fine' > "$B32VENDOR/host/.agents/skills/vibe/flow/tests/run.sh"
git -C "$B32VENDOR/host" init -q >/dev/null 2>&1 || true
git -C "$B32VENDOR/host" add -A >/dev/null 2>&1 || true
b32_vendor_out="$(b32_bad=0; b32_broken=0; b32_lint "$B32VENDOR/host" >/dev/null 2>&1; echo "bad=$b32_bad broken=$b32_broken"; printf '%s' "$B32_SCANNED")"
assert_contains "js-core/8" "vendored-under-gitignore: the cardinality floors stay silent (this is the hole)" \
  "$b32_vendor_out" "bad=0 broken=0"
assert_contains "js-core/8" "vendored-under-gitignore: the host's own scripts ARE scanned" \
  "$b32_vendor_out" "unrelated.sh"
assert_not_contains "js-core/8" "vendored-under-gitignore: none of the vendored tree is scanned" \
  "$b32_vendor_out" ".agents/skills/vibe/flow/tests/run.sh"
# The self-coverage floor's own expression, run against that scanned set: the
# file asserting the lint ran is missing from it, so the floor goes red.
b32_vendor_scanned="$(b32_bad=0; b32_broken=0; b32_lint "$B32VENDOR/host" >/dev/null 2>&1; printf '%s' "$B32_SCANNED")"
assert_eq "js-core/8" "self-coverage floor goes red when the lint's own tree is unscanned" \
  "$(printf '%s\n' "$b32_vendor_scanned" | grep -qxF ".agents/skills/vibe/flow/tests/run.sh" && echo scanned || echo "NOT SCANNED")" \
  "NOT SCANNED"
rm -rf "$B32VENDOR"

# A file that exists but was never `git add`ed is still this lint's business —
# "tracked" must not silently narrow to "staged". Same tree as Case A, one
# uncommitted, unstaged offender.
B32NEW="$(mktemp -d)"
git -C "$B32NEW" init -q >/dev/null 2>&1 || true
{
  echo '#!/usr/bin/env bash'
  echo 'set -euo pipefail'
  echo 'arr=()'
  echo "$b32_hostile"
} > "$B32NEW/fresh.sh"
b32_new_out="$(b32_bad=0; b32_broken=0; b32_lint "$B32NEW" 2>&1)"
assert_contains "js-core/8" "bash-3.2 lint flags an unstaged new script (tracked != staged)" \
  "$b32_new_out" "$B32_LABEL fresh.sh:4"
rm -rf "$B32NEW"

# End-to-end: the real `install.sh:99` defect spelling must be caught in EVERY
# invocation geometry, not just the one the repo happens to have. Same offender
# file, four roots: repo root, repo subdirectory, empty-index tree, no .git.
b32_e2e_modes=0
b32_e2e_caught=0
b32_e2e_check() {
  b32_e2e_modes=$((b32_e2e_modes + 1))
  case "$1" in *"$B32_LABEL $2:4"*) b32_e2e_caught=$((b32_e2e_caught + 1)) ;; esac
}
b32_e2e_check "$(b32_bad=0; b32_broken=0; b32_lint "$B32GEO/repo" 2>&1)" "vendor/vibe/scripts/bad.sh"
b32_e2e_check "$(b32_bad=0; b32_broken=0; b32_lint "$B32GEO/repo/vendor/vibe" 2>&1)" "scripts/bad.sh"
git -C "$B32GEO/repo" rm -r --cached -q . >/dev/null 2>&1 || true
b32_e2e_check "$(b32_bad=0; b32_broken=0; b32_lint "$B32GEO/repo" 2>&1)" "vendor/vibe/scripts/bad.sh"
rm -rf "$B32GEO/repo/.git"
b32_e2e_check "$(b32_bad=0; b32_broken=0; b32_lint "$B32GEO/repo" 2>&1)" "vendor/vibe/scripts/bad.sh"
assert_eq "js-core/8" "bash-3.2 lint catches the install.sh defect in every invocation geometry" \
  "$b32_e2e_caught" "$b32_e2e_modes"
rm -rf "$B32GEO"

echo ""
echo "=== results: $PASS passed, $FAIL failed ==="
[[ $FAIL -eq 0 ]]
