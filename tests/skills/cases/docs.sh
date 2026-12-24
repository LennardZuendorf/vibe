# shellcheck shell=bash
# shellcheck disable=SC2016  # backticks in the expected doc text are literal
# tests/skills/cases/docs.sh — Track E: shipped instructions and repo docs
# (skill-revision/25-27). Sourced by run.sh after lib.sh. Owned by Track E.

# The rendered blocks are the managed regions: `vibe flow render agents-md --check` and
# crates/vibe-flow/tests hold them against the content they come from.
_rules() { awk '/^<!-- vibe:rules -->$/{f=1;next} /^<!-- \/vibe:rules -->$/{f=0} f' "$1"; }

# --- skill-revision/25 — neutral delegation defaults -------------------------
_shipped="$(_rules "$REPO_ROOT/flow/reference/templates/AGENTS.md")"

for _tier in haiku sonnet opus; do
  assert_contains "skill-revision/25" "shipped agents-md names $_tier" "$_shipped" "\`$_tier\`"
done
for _w in '\bme\b' '\bmy\b' 'fable' 'ultracode'; do
  if printf '%s\n' "$_shipped" | grep -Eiq "$_w"; then
    fail "skill-revision/25" "shipped agents-md has no personal wording ($_w)"
  else
    pass "skill-revision/25" "shipped agents-md has no personal wording ($_w)"
  fi
done
assert_contains "skill-revision/25" "shipped agents-md keeps delegation.workflows" "$_shipped" "Dynamic workflows"
_dr="$(grep -c 'render agents-md' "$REPO_ROOT/flow/content/vibe.default.json" || true)"
_dr_bad="$(grep -E 'vibe render agents-md' "$REPO_ROOT/flow/content/vibe.default.json" | grep -c . || true)"
assert_eq "skill-revision/25" "default config has no bare 'vibe render agents-md'" "0" "$_dr_bad"
assert_population "skill-revision/25" "default config render commands examined" "$_dr" 2
_repo_render="$(_rules "$REPO_ROOT/AGENTS.md")"
assert_contains "skill-revision/25" "this repo's render keeps the Fable rule" "$_repo_render" "fable"
assert_contains "skill-revision/25" "this repo's render keeps the ultracode rule" "$_repo_render" "ultracode"
_lines="$(printf '%s\n' "$_repo_render" | wc -l | tr -d ' ')"
if [[ "$_lines" -le 80 ]]; then pass "skill-revision/25" "repo render is <=80 lines ($_lines)"; else fail "skill-revision/25" "repo render is <=80 lines ($_lines)"; fi
_shl="$(printf '%s\n' "$_shipped" | wc -l | tr -d ' ')"
if [[ "$_shl" -le 80 ]]; then pass "skill-revision/25" "shipped render is <=80 lines ($_shl)"; else fail "skill-revision/25" "shipped render is <=80 lines ($_shl)"; fi

# --- skill-revision/26 — template and managed block --------------------------
_tmpl="$REPO_ROOT/flow/reference/templates/AGENTS.md"
_tt="$(tr -s '[:space:]' ' ' < "$_tmpl")"
for _gone in 'The gate teeth live in' 'Approvals are enforced by' 'until F22 ships the binary'; do
  if [[ "$_tt" == *"$_gone"* ]]; then fail "skill-revision/26" "template drops '$_gone'"; else pass "skill-revision/26" "template drops '$_gone'"; fi
done
# The block is short (D59, amended): the cursor writer and the approval rule live in the flow skill.
_fl="$(tr -s '[:space:]' ' ' < "$REPO_ROOT/flow/SKILL.md")"
assert_contains "skill-revision/26" "flow names the cursor writer" "$_fl" 'vibe-flow state set'
assert_contains "skill-revision/26" "flow says what an approval is" "$_fl" \
  'Approval is a literal reply from the user naming the gate (`approve plan`); silence, another gate or your own judgement is not approval.'
assert_contains "skill-revision/26" "flow asks for the plan state before the first write" "$_fl" 'plan approved: yes|no'
assert_contains "skill-revision/26" "template keeps the approval gate" "$_tt" \
  'Get explicit user approval before implementing a planned feature, shipping it, or changing spec rules.'
if [[ "$_tt" == *'## Commands'* ]]; then fail "skill-revision/26" "template carries no command block"
else pass "skill-revision/26" "template carries no command block"; fi
_blk() { awk '/<!-- vibe:instructions:start -->/{f=1} f{print} /<!-- vibe:instructions:end -->/{f=0}' "$1"; }
_d="$(diff <(_blk "$REPO_ROOT/AGENTS.md") <(_blk "$_tmpl") | wc -l | tr -d ' ')"
assert_eq "skill-revision/26" "AGENTS.md vibe:instructions block equals the template" "0" "$_d"

# Task 1: the canonical root route also ships in the managed template.
_route() { awk '/<!-- vibe:route -->/{f=1} f{print} /<!-- \/vibe:route -->/{f=0}' "$1"; }
_root_route="$(_route "$REPO_ROOT/vibe/SKILL.md")"
assert_contains "task-to-pr/1" "root skill supplies the entry route" "$_root_route" '<!-- vibe:route -->'
assert_eq "task-to-pr/1" "managed instructions keep the canonical root route" "$_root_route" "$(_route "$_tmpl")"
_hand="$(awk '/<!-- vibe:instructions:start -->/{f=1} /<!-- vibe:rules -->/{f=0} f' "$_tmpl")"
_states="$(printf '%s\n' "$_hand" | grep -Eo '\b(feature|strategy|setup|quick)\.[a-z]+' | sort -u | tr '\n' ' ')"
assert_eq "skill-revision/26" "template hand-authored half names only setup.apply" "setup.apply " "$_states"

# --- skill-revision/27 — repo docs -------------------------------------------
_README="$REPO_ROOT/README.md"
_CLI="$REPO_ROOT/docs/cli.md"
_AGENTS="$REPO_ROOT/AGENTS.md"
_FREADME="$REPO_ROOT/flow/README.md"
_FAGENTS="$REPO_ROOT/flow/AGENTS.md"
_flat() { cat "$@" | tr -s '[:space:]' ' '; }
_has() { grep -Eq -- "$2" "$1"; }
_section() { awk -v h="$2" '$0 == h { f = 1; next } /^## / && f { exit } f' "$1"; }

_n=0
for _f in "$_README" "$_AGENTS" "$_FREADME" "$_FAGENTS"; do [[ -f "$_f" ]] && _n=$((_n + 1)); done
assert_population "skill-revision/27" "doc files examined" "$_n" 4

# Hook and invariant counts drift; no doc states one.
_count_re='(^|[^A-Za-z])([Tt]hree|[Ff]our|[Ff]ive|[Nn]ine|[Tt]en) (hook|hooks|scripts|write invariants|that block|that warn)'
_hits=0
for _f in "$_README" "$_AGENTS" "$_FREADME" "$_FAGENTS"; do _has "$_f" "$_count_re" && _hits=$((_hits + 1)); done
assert_eq "skill-revision/27" "no doc states a hook, script or invariant count" "0" "$_hits"
_hits=0
for _f in "$_README" "$_AGENTS" "$_FREADME" "$_FAGENTS"; do _has "$_f" 'validate\.sh' && _hits=$((_hits + 1)); done
assert_eq "skill-revision/27" "no doc names validate.sh" "0" "$_hits"

# README claims
_has "$_README" 'no build step|no runtime' && _r=1 || _r=0
assert_eq "skill-revision/27" "README has no 'no build step' / 'no runtime' claim" "0" "$_r"
_has "$_README" 'built%20with-[^)]*[Rr]ust' && _r=0 || _r=1
assert_eq "skill-revision/27" "README built-with badge names Rust" "0" "$_r"
_has "$_README" 'F1–F24|create-issues\.sh' && _r=1 || _r=0
assert_eq "skill-revision/27" "README has no F1–F24 count and no create-issues.sh" "0" "$_r"
_has "$_README" 'cargo install --locked' && _r=0 || _r=1
assert_eq "skill-revision/27" "README installs vibe-spec with cargo install --locked" "0" "$_r"
assert_contains "skill-revision/27" "README tells how to check the binary" "$(_flat "$_README" "$_CLI")" 'vibe-spec --version'
assert_contains "skill-revision/27" "README says the bootstrapper links vibe-spec" "$(_flat "$_README" "$_CLI")" 'links `vibe-spec` and `vibe-flow` beside it'
assert_contains "skill-revision/27" "README shipped section names what works today" "$(cat "$_README" "$_CLI")" '## Shipped and working today'
assert_contains "skill-revision/27" "README names the first release" "$(_flat "$_README" "$_CLI")" 'The first release is `v0.4.0`'
_has "$_README" '^#+ Install' && _r=0 || _r=1
assert_eq "skill-revision/27" "README has an Install section" "0" "$_r"

# flow README claims
_has "$_FREADME" 'no `?/spec`? command' && _r=1 || _r=0
assert_eq "skill-revision/27" "flow README does not deny a /spec command" "0" "$_r"
for _d in 'content/' 'reference/' 'tests/'; do
  assert_contains "skill-revision/27" "flow AGENTS lists $_d" "$(cat "$_FAGENTS")" "\`$_d\`"
done

# Orders arrive on the turn after the cursor moves; `vibe flow orders` recovers them.
for _f in "$_CLI" "$_FREADME"; do
  assert_contains "skill-revision/27" "${_f#"$REPO_ROOT"/} says when orders arrive" "$(_flat "$_f")" 'on the turn after the cursor moves'
  assert_contains "skill-revision/27" "${_f#"$REPO_ROOT"/} says what recovers them" "$(_flat "$_f")" 'recovers them'
done

# The file-tool list given for the flow guard equals the wired matcher.
_matcher="$(awk '/"PreToolUse"/{f=1} f && /"matcher"/{print; exit}' "$REPO_ROOT/.claude/settings.json" | cut -d'"' -f4)"
_want="($(printf '%s' "$_matcher" | tr '|' '/'))"
assert_eq "skill-revision/27" "matcher read from .claude/settings.json" "(Edit/Write/MultiEdit/NotebookEdit/Bash)" "$_want"
_lists=0; _bad=""
for _f in "$_README" "$_CLI" "$_AGENTS" "$_FREADME" "$_FAGENTS"; do
  while IFS= read -r _l; do
    [[ -z "$_l" ]] && continue
    _lists=$((_lists + 1))
    [[ "$_l" == "$_want" ]] || _bad="$_bad $_f:$_l"
  done <<EOL
$(grep -Eo '\((Edit|Write|MultiEdit|NotebookEdit|Bash)(/(Edit|Write|MultiEdit|NotebookEdit|Bash))+\)' "$_f")
EOL
done
assert_population "skill-revision/27" "guard file-tool lists examined" "$_lists" 2
assert_eq "skill-revision/27" "every guard file-tool list equals the matcher" "" "$_bad"

# AGENTS.md user-owned sections
_route="$(_section "$_AGENTS" '## Task routing' | tr -s '[:space:]' ' ')"
assert_contains "skill-revision/27" "Task routing names the superpowers spec path" "$_route" 'docs/superpowers/specs/*-<feature>-design.md'
assert_contains "skill-revision/27" "Task routing names the superpowers plan path" "$_route" 'plans/*-<feature>.md'
assert_contains "skill-revision/27" "Task routing keeps the feature folder as the fallback" "$_route" 'fallback'
assert_contains "skill-revision/27" "Task routing names the fallback folder" "$_route" 'docs/spec/features/<feature>/'
_layout="$(_section "$_AGENTS" '## Repo layout')"
for _d in 'flow/' 'spec/' 'crates/' 'contracts/' 'tests/' 'docs/superpowers/'; do
  assert_contains "skill-revision/27" "Repo layout lists $_d" "$_layout" "$_d"
done
_sl="$(_section "$_AGENTS" '## Spec layout' | tr -s '[:space:]' ' ' | tr '[:upper:]' '[:lower:]')"
assert_contains "skill-revision/27" "Spec layout names hubs" "$_sl" 'hub'
assert_contains "skill-revision/27" "Spec layout names lessons.md" "$_sl" 'lessons.md'
assert_contains "skill-revision/27" "Spec layout names kind folders" "$_sl" 'kind folder'
assert_contains "skill-revision/27" "Boundaries name the real done-check" "$(_flat "$_AGENTS")" 'Run `vibe-spec validate --strict` before claiming work is done'
_cl="$(grep -c 'Track E (shipped instructions and repo docs): pending' "$REPO_ROOT/CHANGELOG.md" || true)"
assert_eq "skill-revision/27" "CHANGELOG Track E line is rewritten" "0" "$_cl"

# --- review-providers/6 — skills, orders, notes and code agree about review ---
_flow="$REPO_ROOT/flow/SKILL.md"
_quick="$REPO_ROOT/quick/SKILL.md"
_review="$REPO_ROOT/review/SKILL.md"
_fallback='Fallback only when vibe review says the host cannot enforce a capability, or no host is named: review with code-reviewer (opus), write the receipt without run:, and state independent: false at the gate. Any other failure is not a verdict.'
# Each skill states the sentence once, on its own line, so the copies cannot drift.
for _f in "$_flow" "$_quick" "$_review"; do
  assert_eq "review_providers_6_fallback" "${_f#"$REPO_ROOT"/} states the fallback sentence" "1" "$(grep -cxF "$_fallback" "$_f" || true)"
done
for _s in feature.verify quick.verify; do
  _o="$(awk -v s="<!-- vibe:orders:$_s -->" '$0 == s { f = 1; next } f { print; exit }' "$_flow")"
  assert_contains "review_providers_6_orders" "$_s orders pass --host and bound the fallback" "$_o" \
    'vibe-flow review --record (--host if asked; cannot enforce: code-reviewer (opus))'
done

# A "Done means" paragraph never counts gaps_found or human_needed as done.
_done="$(awk 'FNR == 1 { p = 0 } /^Done means/ { p = 1 } /^$/ { p = 0 } p' "$REPO_ROOT"/*/SKILL.md)"
assert_contains "review_providers_6_done" "a Done means paragraph was examined" "$_done" 'Done means'
if [[ "$_done" == *gaps_found* || "$_done" == *human_needed* ]]; then
  fail "review_providers_6_done" "no skill counts gaps_found or human_needed as done"
else pass "review_providers_6_done" "no skill counts gaps_found or human_needed as done"; fi

_running="$(_section "$_review" '## Running it')"
_flags="$(grep '^const USAGE' "$REPO_ROOT/crates/vibe-flow/src/cmd/review.rs" | grep -Eo -- '--[a-z-]+' | sort -u)"
assert_population "review_providers_6_flags" "USAGE flags examined" "$(printf '%s\n' "$_flags" | grep -c .)" 8
_miss=""
for _w in $_flags; do [[ "$_running" == *"$_w"* ]] || _miss="$_miss $_w"; done
assert_eq "review_providers_6_flags" "review skill lists every flag of USAGE" "" "$_miss"
for _c in 0 1 2 3; do
  assert_contains "review_providers_6_exit" "review skill lists exit $_c" "$_running" "| $_c |"
done

# _missing_paths FILE... — repo paths with an extension cited in FILE that git does not track.
_missing_paths() {
  local _p _top
  _top="$(git -C "$REPO_ROOT" ls-files | cut -d/ -f1 -s | sort -u | grep -v '^\.' | paste -sd'|' -)"
  grep -ohE "(^|[^A-Za-z0-9_./-])($_top)/[A-Za-z0-9_./-]*\.[a-z]+" "$@" \
    | sed -E 's/^[^A-Za-z]//' | sort -u \
    | while IFS= read -r _p; do
      git -C "$REPO_ROOT" ls-files --error-unmatch -- "$_p" >/dev/null 2>&1 || printf '%s\n' "$_p"
    done
}
_canary="$(mktemp)"
printf '//! mirrors `flow/reference/host-surfaces.json`.\n' > "$_canary"
assert_eq "review_providers_6_paths" "the path check reports a missing path" "flow/reference/host-surfaces.json" "$(_missing_paths "$_canary")"
rm -f "$_canary"
assert_population "review_providers_6_paths" "review sources citing a repo path" \
  "$(grep -lE '(crates|contracts|review|flow|docs)/[A-Za-z0-9_./-]*\.[a-z]+' "$REPO_ROOT"/crates/vibe-flow/src/review/*.rs | grep -c .)" 2
assert_eq "review_providers_6_paths" "no review source cites a path git does not track" "" \
  "$(_missing_paths "$REPO_ROOT"/crates/vibe-flow/src/review/*.rs)"

assert_contains "review_providers_6_arc" "flow arc names the engine as the verify review" "$(_flat "$_flow")" \
  'Verify review is `vibe-flow review`'
assert_contains "review_providers_6_lifecycle" "spec feature lifecycle points at vibe review" \
  "$(_section "$REPO_ROOT/spec/feature.md" '## Lifecycle')" 'vibe review'
assert_contains "review_providers_6_note" "flow-review says only the prose names start and fetch" \
  "$(_flat "$REPO_ROOT/docs/spec/tech/flow-review.md")" 'the orders call only `vibe-flow review --record`'
assert_contains "review_providers_6_headless" "headless note points at flow-review.md" \
  "$(_flat "$REPO_ROOT/docs/spec/tech/flow-headless-review.md")" 'Status: not built as written.'

_host_note='A request for `--host` alone is not "no host is named": pass the host you run on.'
for _f in "$_flow" "$_quick" "$_review"; do
  assert_contains "review_providers_6_host" "${_f#"$REPO_ROOT"/} says a --host request is not the fallback" "$(_flat "$_f")" "$_host_note"
done
assert_contains "review_providers_6_exit" "review skill limits the exit table to the blocking run" "$(printf '%s' "$_running" | tr -s '[:space:]' ' ')" \
  '`start` and `fetch` exit 0 on success'
assert_contains "review_providers_6_rules" "flow gives the fallback reviewer the cited rules" "$(_flat "$_flow")" \
  'Give that reviewer the requirement and the rules its `## Context` cites, as committed at the branch point.'
assert_contains "review_providers_6_done" "quick routes human_needed back unless the fallback applies" "$(_flat "$_quick")" \
  'unless the fallback applies'
