#!/usr/bin/env bash
# tests/release-homebrew.sh — hermetic tests for scripts/release/homebrew.sh and the formula
# template it renders, plus the release workflow step that publishes it. Fixture tarballs and
# a throwaway git repo stand in for a release and the real tap; nothing touches the network,
# Homebrew or the repo.
#
# Usage: bash tests/release-homebrew.sh
# Exit 0 = every check passed; 1 = at least one failed.
# The `cond && pass || fail` reporting idiom is intentional: pass()/fail() always return 0.
# shellcheck disable=SC2015
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
HB="$ROOT/scripts/release/homebrew.sh"
TPL="$ROOT/packaging/homebrew"
WF="$ROOT/.github/workflows/release.yml"
SCRATCH="$(mktemp -d "${TMPDIR:-/tmp}/vibe-homebrew-test.XXXXXX")"
SCRATCH="$(cd "$SCRATCH" && pwd -P)"
trap 'rm -rf "$SCRATCH"' EXIT

PASS=0
FAIL=0
pass() { echo "  PASS [$1] $2"; PASS=$((PASS + 1)); }
fail() { echo "  FAIL [$1] $2"; FAIL=$((FAIL + 1)); }
has() { [[ "$1" == *"$2"* ]]; }

TRIPLES="aarch64-apple-darwin x86_64-apple-darwin aarch64-unknown-linux-musl x86_64-unknown-linux-musl"
CARGO_VER="$(awk '/^\[/ { w = ($0 == "[workspace.package]") } w && /^version[ \t]*=/ { gsub(/^[^"]*"|".*$/, ""); print; exit }' "$ROOT/Cargo.toml")"
VER="$CARGO_VER"
RC_VER="$CARGO_VER-rc"
REPO="LennardZuendorf/vibe"

echo "=== release-homebrew ==="
[[ -n "$CARGO_VER" ]] && pass "cargo-version" "workspace version is $CARGO_VER" || fail "cargo-version" "cannot read the workspace version"

# The tree must carry the renderer and the formula template; fail early and loudly.
missing=0
for f in "$HB" "$TPL/Formula/vibe-kit.rb.in" "$WF"; do
  [[ -f "$f" ]] || { fail "present" "missing ${f#"$ROOT"/}"; missing=1; }
done
[[ $missing -eq 0 ]] || { echo "=== results: $PASS passed, $FAIL failed ==="; exit 1; }
pass "present" "renderer, formula template and release workflow exist"

# Tap-level files belong to the shared tap, not to vibe: vibe must not ship templates for them.
if [[ -e "$TPL/README.md.in" || -e "$TPL/verify.yml.in" ]]; then
  fail "no-tap-templates" "packaging/homebrew still ships tap-level templates"
else
  pass "no-tap-templates" "vibe ships no tap README or tap CI template"
fi

sums_of() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$@"; else shasum -a 256 "$@"; fi; }
digest() { sums_of "$1" | cut -d' ' -f1; }

make_dist() { # <dir> <version>
  local d="$1" v="$2" t
  mkdir -p "$d"
  for t in $TRIPLES; do
    printf 'fake tarball %s %s\n' "$v" "$t" >"$d/vibe-$v-$t.tar.gz"
  done
  (cd "$d" && sums_of vibe-*.tar.gz | LC_ALL=C sort -k2 >SHA256SUMS)
}
make_tap() { # <dir>
  mkdir -p "$1/Formula" "$1/.github/workflows"
  git -C "$1" init -q 2>/dev/null
}
run_hb() { OUT="$(sh "$HB" "$@" 2>&1)"; RC=$?; }

# The release workflow's steps, for the checks below. Both helpers are their own
# functions on purpose: a multi-line awk program written inside `"$( … '…' … )"`
# is inside double quotes, where its single quotes are literal and `$0` expands
# in the wrong shell — the program is mangled and prints nothing, which reads as
# a pass. Keep every awk program in a function body.
yaml_step_block() { # <regex a step's own lines must contain> — that step's block
  printf '%s\n' "$W" | awk -v want="$1" '
    /^      - / { if (buf ~ want) { printf "%s", buf; exit } buf = "" }
    { buf = buf $0 "\n" }
    END { if (buf ~ want) printf "%s", buf }
  '
}

checkout_audit() { # <workflow files> — one line per checkout without persist-credentials
  awk '
    function flush() {
      if (buf ~ /uses: actions\/checkout@/ && buf !~ /persist-credentials: false/)
        printf "  %s:%d checkout without persist-credentials\n", FILENAME, first
      buf = ""
    }
    /^[[:space:]]*- / { flush(); first = FNR }
    { buf = buf $0 "\n" }
    END { flush() }
  ' "$@"
}

D1="$SCRATCH/dist"
make_dist "$D1" "$VER"

# ---- 1. a verified dist renders the formula ------------------------------------
T1="$SCRATCH/tap1"
make_tap "$T1"
run_hb "$D1" "$T1"
[[ $RC -eq 0 ]] && pass "render-ok" "renders a stable dist (exit 0)" || fail "render-ok" "exit $RC: $OUT"
F1="$T1/Formula/vibe-kit.rb"
[[ -f "$F1" ]] && pass "render-file" "wrote Formula/vibe-kit.rb" || fail "render-file" "missing Formula/vibe-kit.rb"
F1_TXT="$(cat "$F1" 2>/dev/null)"
has "$F1_TXT" "class VibeKit < Formula" && pass "formula-class" "formula class is VibeKit" || fail "formula-class" "no class"
if printf '%s\n' "$F1_TXT" | grep -q '^  version "'; then
  fail "formula-version" "explicit version stanza alongside a versioned URL"
elif has "$F1_TXT" "/download/v$VER/"; then
  pass "formula-version" "version $VER comes from the URL, no redundant stanza"
else
  fail "formula-version" "no v$VER URL"
fi
has "$F1_TXT" "https://github.com/$REPO" && pass "formula-homepage" "homepage points at $REPO" || fail "formula-homepage" "homepage wrong"
[[ "$(printf '%s\n' "$F1_TXT" | grep -c 'url "')" == 4 ]] && pass "formula-urls" "four url stanzas" || fail "formula-urls" "url count != 4"
[[ "$(printf '%s\n' "$F1_TXT" | grep -c 'sha256 "')" == 4 ]] && pass "formula-shas" "four sha256 stanzas" || fail "formula-shas" "sha256 count != 4"
[[ "$(printf '%s\n' "$F1_TXT" | grep -c 'on_arm do')" == 2 && "$(printf '%s\n' "$F1_TXT" | grep -c 'on_intel do')" == 2 ]] &&
  pass "formula-arch" "two on_arm and two on_intel blocks" || fail "formula-arch" "arch blocks wrong"
has "$F1_TXT" "on_macos do" && has "$F1_TXT" "on_linux do" && pass "formula-os" "separate macOS and Linux blocks" || fail "formula-os" "OS blocks missing"
has "$F1_TXT" 'bin.install "vibe"' && pass "formula-bin" "installs vibe into bin" || fail "formula-bin" "no bin.install"
has "$F1_TXT" 'bin.install_symlink "vibe" => "vibe-spec"' && pass "formula-link-spec" "creates vibe-spec symlink" || fail "formula-link-spec" "no vibe-spec symlink"
has "$F1_TXT" 'bin.install_symlink "vibe" => "vibe-flow"' && pass "formula-link-flow" "creates vibe-flow symlink" || fail "formula-link-flow" "no vibe-flow symlink"
has "$F1_TXT" 'bin.install_symlink "vibe" => "vibekit"' && pass "formula-link-kit" "creates vibekit symlink" || fail "formula-link-kit" "no vibekit symlink"
has "$F1_TXT" 'Regexp.escape(version.to_s)' && pass "formula-test-version" "test asserts version.to_s against --version" || fail "formula-test-version" "test does not assert the version"
has "$F1_TXT" ':symlink?' && has "$F1_TXT" '.realpath' && pass "formula-test-links" "test asserts both symlinks resolve" || fail "formula-test-links" "test does not check symlink resolution"

# Every <url, sha256> pair must be exactly the fixture's asset and digest.
EXPECTED=""
for t in $TRIPLES; do
  EXPECTED="$EXPECTED$(printf '%s %s\n' \
    "https://github.com/$REPO/releases/download/v$VER/vibe-$VER-$t.tar.gz" \
    "$(digest "$D1/vibe-$VER-$t.tar.gz")")"$'\n'
done
PAIRS="$(awk '
  /url "/ { u = $0; sub(/.*url "/, "", u); sub(/".*/, "", u) }
  /sha256 "/ { s = $0; sub(/.*sha256 "/, "", s); sub(/".*/, "", s); if (u != "") { print u, s; u = "" } }
' "$F1" | LC_ALL=C sort)"
[[ "$PAIRS" == "$(printf '%s' "$EXPECTED" | LC_ALL=C sort)" ]] &&
  pass "formula-pairs" "all four url/sha256 pairs match the dist" || fail "formula-pairs" "pairs differ: $PAIRS"
has "$PAIRS" "aarch64-unknown-linux-musl.tar.gz" && has "$PAIRS" "x86_64-unknown-linux-musl.tar.gz" &&
  pass "formula-musl" "Linux uses the musl tarballs" || fail "formula-musl" "Linux does not use musl"
if grep -q '{{' "$F1"; then fail "no-placeholders" "the rendered formula still contains {{"
else pass "no-placeholders" "no unrendered placeholders remain"; fi

# ---- 1b. the renderer owns one file in a shared tap ------------------------------
# The tap also carries shards' packages and the tap-level README, packages.json and CI. A
# render must leave every one of them byte-identical and create no project file beside them.
T_OWN="$SCRATCH/tap-shared"
make_tap "$T_OWN"
printf 'tap readme\n' >"$T_OWN/README.md"
printf '{"schema_version":1}\n' >"$T_OWN/packages.json"
printf 'class ShardsCli < Formula\nend\n' >"$T_OWN/Formula/shards-cli.rb"
mkdir -p "$T_OWN/Casks"
printf 'cask "shards" do\nend\n' >"$T_OWN/Casks/shards.rb"
printf 'name: Verify tap\n' >"$T_OWN/.github/workflows/verify.yml"
shared_digests() { for f in README.md packages.json Formula/shards-cli.rb Casks/shards.rb .github/workflows/verify.yml; do digest "$T_OWN/$f"; done; }
tap_files() { (cd "$1" && find . -type f -not -path './.git/*' | LC_ALL=C sort); }
files_before="$(tap_files "$T_OWN")"
before_shared="$(shared_digests)"
run_hb "$D1" "$T_OWN"
files_after="$(tap_files "$T_OWN")"
after_shared="$(shared_digests)"
[[ $RC -eq 0 && "$before_shared" == "$after_shared" ]] && pass "shared-untouched" "shared tap files are byte-identical after a render" ||
  fail "shared-untouched" "rc=$RC or a shared tap file changed"
[[ -f "$T_OWN/Formula/vibe-kit.rb" ]] && pass "shared-owned-written" "vibe writes its own Formula/vibe-kit.rb" || fail "shared-owned-written" "no Formula/vibe-kit.rb"
added="$(LC_ALL=C comm -13 <(printf '%s\n' "$files_before") <(printf '%s\n' "$files_after"))"
[[ "$added" == "./Formula/vibe-kit.rb" ]] && pass "shared-no-extra" "the only new file is Formula/vibe-kit.rb" || fail "shared-no-extra" "new files: $added"

# ---- 1c. the release notifies the tap; the tap's reconciler renders and merges ---
# vibe no longer pushes to the tap. The publish job sends one repository_dispatch after the
# release is public; a missing token or a failed dispatch fails the job loudly.
W="$(cat "$WF")"
step_block() { # <step name> — that step's own lines
  printf '%s\n' "$W" | awk -v want="name: $1" '
    /^      - / { if (on) exit; on = index($0, want) > 0 }
    on { print }
  '
}
step_run() { # <step name> — the shell under that step's `run: |`
  step_block "$1" | awk '
    /^        run: \|/ { body = 1; next }
    body && /^          / { sub(/^          /, ""); print; next }
    body { exit }
  '
}

# The notify is the tap's shared workflow (homebrew-tap .github/workflows/notify.yml): one
# implementation for every product, which dispatches and never waits for the tap. Its own job, so a
# missing tap secret cannot make `publish` red and skip the install gate.
notify_job="$(awk '/^  notify-tap:/{f=1; print; next} f && /^  [A-Za-z0-9_.-]+:[[:space:]]*$/{exit} f{print}' "$WF")"
[[ -n "$notify_job" ]] && pass "wf-notify-job" "release.yml has a notify-tap job" || fail "wf-notify-job" "no notify-tap job"
has "$notify_job" "uses: LennardZuendorf/homebrew-tap/.github/workflows/notify.yml@main" &&
  pass "wf-notify-shared" "notify-tap calls the tap's shared notify workflow" ||
  fail "wf-notify-shared" "notify-tap does not call LennardZuendorf/homebrew-tap/.github/workflows/notify.yml@main"
# shellcheck disable=SC2016 # the ${{ }} is workflow syntax, matched literally
has "$notify_job" 'token: ${{ secrets.HOMEBREW_TAP_TOKEN }}' && pass "wf-notify-token" "the tap token is passed as the shared workflow's secret" ||
  fail "wf-notify-token" "notify-tap does not pass secrets.HOMEBREW_TAP_TOKEN as token"
notify_job_if="$(printf '%s\n' "$notify_job" | awk '/^    if:/{print; exit}')"
stable_only() { [ "$1" = "    if: needs.plan.outputs.publish == 'true' && needs.plan.outputs.prerelease != 'true'" ]; }
stable_only "$notify_job_if" && pass "wf-stable-only" "the tap is notified for published stable releases only" ||
  fail "wf-stable-only" "notify-tap is not gated on publish && stable: $notify_job_if"
stable_only "${notify_job_if/&&/||}" && fail "wf-stable-only-control" "the stable gate accepts a permissive || condition" ||
  pass "wf-stable-only-control" "a permissive || condition fails the stable gate"
has "$notify_job" "needs: [plan, publish]" && pass "wf-notify-after-publish" "notify-tap waits for publish" ||
  fail "wf-notify-after-publish" "notify-tap does not need publish"
if grep -q 'homebrew-tap/dispatches' <<<"$W"; then
  fail "wf-notify-single" "release.yml still dispatches to the tap itself instead of through the shared workflow"
else
  pass "wf-notify-single" "the only dispatch is the shared workflow's"
fi
if has "$W" "homebrew.sh dist tap" || printf '%s\n' "$W" | grep -Eq 'git -C tap|tap_git|repository: LennardZuendorf/homebrew-tap'; then
  fail "wf-no-tap-push" "the workflow still renders into or pushes to the tap"
else
  pass "wf-no-tap-push" "the workflow no longer renders into or pushes to the tap"
fi

unscoped="$(checkout_audit "$ROOT"/.github/workflows/*.yml)"
[[ -z "$unscoped" ]] && pass "wf-checkout-scope" "every checkout in .github/workflows is credential-free" ||
  fail "wf-checkout-scope" "$unscoped"
printf '%s\n' '      - uses: actions/checkout@v4' '        with:' '          path: unscoped' >"$SCRATCH/unscoped.yml"
control="$(checkout_audit "$SCRATCH/unscoped.yml")"
[[ -n "$control" ]] && pass "wf-checkout-scope-control" "CONTROL: an unscoped checkout is reported" ||
  fail "wf-checkout-scope-control" "the audit misses a checkout without persist-credentials"

# A published release is immutable. The shipped shell, executed with a stub `gh` on PATH: a
# published release is refused before any upload, a draft may be replaced, a missing one is created.
PUBLISH_STEP="Create or update the release"
publish_body="$(step_run "$PUBLISH_STEP")"
[[ -n "$publish_body" ]] && pass "wf-publish-extract" "the publish step's shell was extracted" ||
  fail "wf-publish-extract" "could not extract the '$PUBLISH_STEP' shell"
STUB="$SCRATCH/stub"
PUB="$SCRATCH/pub"
mkdir -p "$PUB/dist"
: >"$PUB/dist/vibe-0.0.0-x.tar.gz"
: >"$PUB/dist/SHA256SUMS"
for state in published draft missing; do
  mkdir -p "$STUB/$state"
  cat >"$STUB/$state/gh" <<GH
#!/bin/sh
printf '%s\\n' "\$*" >>"$STUB/$state.calls"
case "\$1 \$2" in
  "release view")
    case \$* in *isDraft*) ;; *) exit 0 ;; esac
    case $state in published) echo false ;; draft) echo true ;; missing) exit 1 ;; esac ;;
esac
exit 0
GH
  chmod +x "$STUB/$state/gh"
done
run_publish() { # <state>
  (cd "$PUB" && env TAG=v0.0.0 PRERELEASE=false PATH="$STUB/$1:$PATH" sh -eu -c "$publish_body" 2>&1)
}
P_OUT="$(run_publish published)"; P_RC=$?
if [[ $P_RC -eq 1 && "$P_OUT" == *"is already published and its assets are immutable"* ]] && ! grep -q 'release upload' "$STUB/published.calls"; then
  pass "wf-publish-immutable" "a published release is refused before any upload"
else
  fail "wf-publish-immutable" "rc=$P_RC $P_OUT"
fi
P_OUT="$(run_publish draft)"; P_RC=$?
[[ $P_RC -eq 0 ]] && grep -q 'release upload v0.0.0 --clobber' "$STUB/draft.calls" &&
  pass "wf-publish-draft" "a draft release may still have its assets replaced" ||
  fail "wf-publish-draft" "rc=$P_RC $P_OUT"
P_OUT="$(run_publish missing)"; P_RC=$?
[[ $P_RC -eq 0 ]] && grep -q 'release create v0.0.0 --verify-tag --draft' "$STUB/missing.calls" && ! grep -q 'release upload' "$STUB/missing.calls" &&
  pass "wf-publish-create" "a missing release is created as a draft" ||
  fail "wf-publish-create" "rc=$P_RC $P_OUT"

# ---- 2. dry run -----------------------------------------------------------------
T2="$SCRATCH/tap-dry"
run_hb "$D1" "$T2" --dry-run
[[ $RC -eq 0 ]] && pass "dry-ok" "--dry-run exits 0" || fail "dry-ok" "exit $RC: $OUT"
has "$OUT" "class VibeKit < Formula" && pass "dry-prints" "--dry-run prints the formula" || fail "dry-prints" "formula not printed"
[[ ! -e "$T2" ]] && pass "dry-untouched" "--dry-run does not create the tap" || fail "dry-untouched" "dry run wrote to $T2"

# ---- 3. corrupt and missing inputs ----------------------------------------------
D2="$SCRATCH/dist-bad"
cp -R "$D1" "$D2"
awk 'NR == 1 { c = substr($1, 1, 1); $1 = (c == "0" ? "1" : "0") substr($1, 2) } { print }' OFS='  ' "$D2/SHA256SUMS" >"$D2/S.tmp" && mv "$D2/S.tmp" "$D2/SHA256SUMS"
T3="$SCRATCH/tap-bad"
make_tap "$T3"
run_hb "$D2" "$T3"
[[ $RC -ne 0 ]] && has "$OUT" "checksum mismatch" && pass "bad-hash" "a hash that does not match the tarball is refused" || fail "bad-hash" "rc=$RC $OUT"
[[ ! -e "$T3/Formula/vibe-kit.rb" ]] && pass "bad-hash-clean" "nothing is written on a mismatch" || fail "bad-hash-clean" "formula written anyway"

D3="$SCRATCH/dist-missing"
cp -R "$D1" "$D3"
rm -f "$D3/vibe-$VER-x86_64-apple-darwin.tar.gz"
run_hb "$D3" "$T3"
[[ $RC -ne 0 ]] && has "$OUT" "missing" && pass "missing-tarball" "a missing tarball is refused" || fail "missing-tarball" "rc=$RC $OUT"

D4="$SCRATCH/dist-nosums"
mkdir -p "$D4"
cp "$D1"/vibe-*.tar.gz "$D4/"
run_hb "$D4" "$T3"
[[ $RC -ne 0 ]] && has "$OUT" "SHA256SUMS" && pass "missing-sums" "a missing SHA256SUMS is refused" || fail "missing-sums" "rc=$RC $OUT"

D5="$SCRATCH/dist-extra"
cp -R "$D1" "$D5"
printf '%s  %s\n' "$(digest "$D1/vibe-$VER-aarch64-apple-darwin.tar.gz")" "vibe-$VER-riscv64-unknown-linux-musl.tar.gz" >>"$D5/SHA256SUMS"
run_hb "$D5" "$T3"
[[ $RC -ne 0 ]] && has "$OUT" "unexpected asset" && pass "extra-asset" "an unknown asset in SHA256SUMS is refused" || fail "extra-asset" "rc=$RC $OUT"

# ---- 4. prerelease gating --------------------------------------------------------
DRC="$SCRATCH/dist-rc"
make_dist "$DRC" "$RC_VER"
TRC="$SCRATCH/tap-rc"
make_tap "$TRC"
run_hb "$DRC" "$TRC"
[[ $RC -ne 0 ]] && has "$OUT" "prerelease" && pass "rc-refused" "a prerelease is refused without --allow-prerelease" || fail "rc-refused" "rc=$RC $OUT"
[[ ! -e "$TRC/Formula/vibe-kit.rb" ]] && pass "rc-clean" "nothing is written for a refused prerelease" || fail "rc-clean" "formula written"
run_hb "$DRC" "$TRC" --allow-prerelease
[[ $RC -eq 0 ]] && pass "rc-allowed" "--allow-prerelease renders it" || fail "rc-allowed" "rc=$RC $OUT"
FRC="$(cat "$TRC/Formula/vibe-kit.rb" 2>/dev/null)"
has "$FRC" "/download/v$RC_VER/" && pass "rc-formula" "the formula pins the prerelease tag" || fail "rc-formula" "wrong prerelease output"

# ---- 5. unknown placeholders -----------------------------------------------------
FR="$SCRATCH/fakeroot"
mkdir -p "$FR/scripts/release" "$FR/packaging/homebrew/Formula"
cp "$HB" "$FR/scripts/release/homebrew.sh"
cp "$TPL/Formula/vibe-kit.rb.in" "$FR/packaging/homebrew/Formula/"
printf '\n{{NOT_A_REAL_VALUE}}\n' >>"$FR/packaging/homebrew/Formula/vibe-kit.rb.in"
T4="$SCRATCH/tap-ph"
make_tap "$T4"
OUT="$(sh "$FR/scripts/release/homebrew.sh" "$D1" "$T4" 2>&1)"; RC=$?
[[ $RC -ne 0 ]] && has "$OUT" "unknown placeholder {{NOT_A_REAL_VALUE}}" && pass "unknown-placeholder" "an unknown placeholder is refused, not rendered empty" || fail "unknown-placeholder" "rc=$RC $OUT"
[[ ! -e "$T4/Formula/vibe-kit.rb" ]] && pass "unknown-clean" "nothing is written when a placeholder is unknown" || fail "unknown-clean" "formula written"

# ---- 6. idempotence --------------------------------------------------------------
before="$(digest "$F1")"
run_hb "$D1" "$T1"
[[ $RC -eq 0 && "$(digest "$F1")" == "$before" ]] && pass "rerun" "re-rendering the same dist is idempotent" || fail "rerun" "rc=$RC or bytes changed"

# ---- 7. usage and static checks --------------------------------------------------
run_hb
[[ $RC -eq 1 ]] && has "$OUT" "usage:" && pass "usage" "missing arguments print usage, exit 1" || fail "usage" "rc=$RC $OUT"
run_hb "$D1" "$T1" --bogus
[[ $RC -ne 0 ]] && pass "bad-option" "an unknown option is refused" || fail "bad-option" "accepted --bogus"
if command -v ruby >/dev/null 2>&1; then
  OUT="$(ruby -c "$F1" 2>&1)"; RC=$?
  [[ $RC -eq 0 ]] && pass "ruby-syntax" "ruby -c accepts the rendered formula" || fail "ruby-syntax" "$OUT"
else
  echo "  SKIP [ruby-syntax] ruby not installed"
fi
# ---- render entry point: run from a different cwd with relative args ------------
RENDER="$TPL/render"
RX="$SCRATCH/render-cwd"
mkdir -p "$RX"
cp -R "$D1" "$RX/rel"
OUT="$(cd "$RX" && sh "$RENDER" rel out 2>&1)"; RC=$?
[[ $RC -eq 0 ]] && pass "entry-ok" "render entry point exits 0 from another cwd" || fail "entry-ok" "exit $RC: $OUT"
ENTRY_FILES="$(cd "$RX/out" 2>/dev/null && find . -type f | LC_ALL=C sort | tr '\n' ' ')"
[[ "$ENTRY_FILES" == "./Formula/vibe-kit.rb " ]] && pass "entry-files" "writes exactly Formula/vibe-kit.rb" || fail "entry-files" "wrote: $ENTRY_FILES"
ENTRY_OK=1
while read -r sum name; do
  grep -q "/$name\"" "$RX/out/Formula/vibe-kit.rb" 2>/dev/null && grep -q "sha256 \"$sum\"" "$RX/out/Formula/vibe-kit.rb" 2>/dev/null || ENTRY_OK=0
done <"$D1/SHA256SUMS"
[[ $ENTRY_OK -eq 1 ]] && pass "entry-sums" "url and sha256 lines match SHA256SUMS" || fail "entry-sums" "formula does not match the fixture SHA256SUMS"
OUT="$(cd "$RX" && sh "$RENDER" nope out2 2>&1)"; RC=$?
if [[ $RC -ne 0 && ! -e "$RX/out2/Formula/vibe-kit.rb" ]]; then pass "entry-fail" "bad release dir fails and leaves no partial file"; else fail "entry-fail" "exit $RC, partial file present"; fi
[[ -x "$RENDER" ]] && pass "entry-exec" "render is executable" || fail "entry-exec" "render is not executable"

OUT="$(sh -n "$HB" 2>&1)"; RC=$?
[[ $RC -eq 0 ]] && pass "posix-sh" "the renderer parses as POSIX sh" || fail "posix-sh" "$OUT"
if command -v shellcheck >/dev/null 2>&1; then
  OUT="$(shellcheck "$HB" 2>&1)"; RC=$?
  [[ $RC -eq 0 ]] && pass "shellcheck" "the renderer is shellcheck-clean" || fail "shellcheck" "$OUT"
  OUT="$(shellcheck -s sh "$TPL/render" 2>&1)"; RC=$?
  [[ $RC -eq 0 ]] && pass "shellcheck-render" "the render entry point is shellcheck-clean" || fail "shellcheck-render" "$OUT"
else echo "  SKIP [shellcheck] shellcheck not installed"; fi

echo "=== results: $PASS passed, $FAIL failed ==="
[[ $FAIL -eq 0 ]]
