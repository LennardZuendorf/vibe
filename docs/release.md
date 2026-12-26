# Release runbook

The one path from a version bump to a Homebrew formula. It assumes `main` is green and the
repository is `LennardZuendorf/vibe`.

A release is a **tag push**, nothing else:

```
vX.Y.Z tag on a merged main commit
  -> release.yml: plan -> build (4 targets) -> assemble -> publish
       -> clean-install   (after publish)
       -> notify-tap      (after publish, stable tags only)
```

The release run does not write the Homebrew tap, and the Homebrew install check is not one of its jobs.

## 0. Set the values used below

```bash
NEW=0.7.1                 # new version, no leading v
TAG="v$NEW"
gh auth status            # the release itself authenticates with GITHUB_TOKEN
```

`HOMEBREW_TAP_TOKEN` must be a repository secret before the tag is pushed. Without it `publish`
still succeeds and `notify-tap` fails: the release is public and the tap never hears about it.

## 1. Bump the version in four places

| File | Change |
|---|---|
| `Cargo.toml` | `[workspace.package] version = "<NEW>"` |
| `Cargo.lock` | the four workspace crates (`vibe`, `vibe-core`, `vibe-spec`, `vibe-flow`) |
| `contracts/spec-mcp-dependencies.json` | 11 occurrences today: five package `version` fields and six `vibe-core@…`, `vibe-flow@…`, `vibe-spec@…` dependency strings |
| `CHANGELOG.md` | a new `## [<NEW>] — YYYY-MM-DD` section directly under `## [Unreleased]` |

```bash
OLD=$(sh scripts/package-release.sh --cargo-version)   # e.g. 0.7.0
git switch -c "release/$TAG"

# Edit the one `version =` line under [workspace.package] in Cargo.toml, then:
cargo update --workspace
git diff --stat Cargo.lock            # only the five workspace entries' version lines

# The contracts pin is a literal copy of the resolved graph; replace every old version.
perl -pi -e "s/\Q$OLD\E/$NEW/g" contracts/spec-mcp-dependencies.json
grep -o "$NEW" contracts/spec-mcp-dependencies.json | wc -l   # 11
```

Write the changelog section by hand in the existing style (`### Added`, `### Changed`,
`### Fixed`), and leave `## [Unreleased]` in place above it. The heading is a gate, not a
convention: `cargo test -p vibe --test changelog` (part of the `docs` suite a `CHANGELOG.md` edit
runs) refuses a file whose first section is not `## [Unreleased]`, whose `[Unreleased]:` ref does
not compare the newest release to HEAD, or whose version sections lack their link definitions.

## 2. Verify before opening the PR

```bash
cargo test -p vibe --test workspace_graph   # exact package/version/edge graph
bash tests/release-publish-immutable.sh            # publish refuses a published release
bash tests/release-homebrew.sh                     # renders the formula from a fixture dist
```

`release-publish-immutable.sh` extracts the real `publish` step and runs it against a stub `gh`.
`release-homebrew.sh` renders the formula from a fixture dist.

## 3. Open and merge the release PR

```bash
git add Cargo.toml Cargo.lock contracts/spec-mcp-dependencies.json CHANGELOG.md
git commit -m "release: $TAG"
git push -u origin "release/$TAG"
gh pr create --title "release: $TAG" --body "Version bump and changelog for $TAG."
gh pr checks --watch
gh pr merge --squash --delete-branch
```

## 4. Tag the merged commit

```bash
git switch main
git pull --ff-only
git status --porcelain          # must be empty
git tag -a "$TAG" -m "$TAG"
git push origin "$TAG"
```

Tag the merge commit that is on `main`, not the release branch. The tag push is what starts the
release. The tag must be `v<Cargo workspace version>`; a suffix (`v0.8.0-rc`) makes a GitHub
prerelease, and prereleases never notify the tap.

## 5. Watch the release run

```bash
RUN=$(gh run list --workflow=release.yml --limit 1 --json databaseId --jq '.[0].databaseId')
gh run watch "$RUN" --exit-status
```

| Job | What a green one proves |
|---|---|
| `plan` | the tag matches `Cargo.toml`; only a tag push publishes |
| `build` | four tarballs; each packaged binary is smoke-run on its runner (x86_64 macOS is skipped when the runner has no Rosetta) |
| `assemble` | `SHA256SUMS` covers exactly the four assets, and `install.sh` installs from them |
| `publish` | the release was created as a draft, uploaded, then published |
| `clean-install` | the curl one-liner installs the published assets on Linux and macOS with no Rust |
| `notify-tap` | the tap was notified: the dispatch returned success (stable tags only) |

`notify-tap` does not wait for the tap. A red `clean-install` after a green `publish` means the
release is already public — the run's colour is the only remaining report.

## 6. Confirm the release and the tap

```bash
gh release view "$TAG" --json isDraft,isPrerelease,assets \
  --jq '.isDraft, .isPrerelease, (.assets[].name)'
```

Expect `false`, `false`, four `vibe-$NEW-<triple>.tar.gz` names, and `SHA256SUMS`.

The tap is shared and trails the release by minutes: its publish run opens an auto-merge PR, and
`Verify tap` must pass before it lands. Check it, do not wait on it inside the release run:

```bash
gh pr list -R LennardZuendorf/homebrew-tap --state all --limit 5
gh run list -R LennardZuendorf/homebrew-tap --limit 5
gh api repos/LennardZuendorf/homebrew-tap/contents/Formula/vibe-kit.rb \
  -H "Accept: application/vnd.github.raw" | grep -n "download/v$NEW"
```

## 7. Re-check the Homebrew install path

`weekly.yml` checks it every Monday at 04:17 UTC against `releases/latest`. Dispatch it once the tap
carries the tag, or any time the formula is in doubt (stable tags only):

```bash
gh workflow run weekly.yml -f tag="$TAG"
```

The tap only ever carries the newest stable version, so an older tag will fail this gate.

## 8. What users must do

Fresh machine:

```bash
brew install LennardZuendorf/tap/vibe-kit
```

Existing install — a third-party tap is not refreshed by `brew upgrade` on its own:

```bash
brew update
brew upgrade vibe-kit        # or: brew reinstall vibe-kit
command -v vibe              # must be the Homebrew bin
vibe --version
```

An earlier `vibe` on `PATH` shadows the Homebrew one: usually `~/.cargo/bin/vibe` from
`cargo install`, sometimes `~/.local/bin/vibe` from `install.sh`. Remove it or put Homebrew's
`bin` first.

## Rules that are not negotiable

- **A published release is immutable.** `publish` reads the release's `isDraft` and exits 1 with
  `is already published and its assets are immutable` instead of uploading. Never "Re-run all
  jobs" for a published tag: `publish` runs again, refuses, and every job after it is skipped.
  Re-run only the job that failed, or cut the next patch.
- **The release never writes the tap.** `notify-tap` calls the tap's shared
  `LennardZuendorf/homebrew-tap/.github/workflows/notify.yml@main`, which sends one
  `repository_dispatch` (`event_type=release`, project and tag). The tap renders
  `packaging/homebrew/render <release-dir> <out-dir>` from the source at the release tag, opens
  its own auto-merge PR, and merges once `Verify tap` passes.
- **The Homebrew check is not a release job.** It lives in `weekly.yml`, a schedule plus dispatch against
  `releases/latest`, because the tap trails `publish` by tens of minutes (v0.6.3 was published at
  11:22Z; its formula reached tap main at 11:58Z).
- **The renderer refuses a formula line over 118 characters** (`url` lines exempt) because
  `brew style` rejects it. The guard lives in `scripts/release/homebrew.sh`; the tap renders from
  the tag, so a bad line cannot be fixed after the tag exists — only cut again.

## When things go wrong

| Symptom | Action |
|---|---|
| `plan`: `tag vX.Y.Z does not match the Cargo workspace version` | The tag and `Cargo.toml` disagree. Nothing was published: `git push origin ":refs/tags/$TAG"`, delete it locally, fix the bump, tag the merge commit again. |
| `build` or `assemble` red | No release exists yet. Fix on `main`, delete the tag, re-tag the new merge commit. |
| `publish`: `is already published and its assets are immutable` | Expected refusal; the release is public and untouched. Do not retry. If the assets are wrong, cut the next patch. |
| `publish` red before the release existed, or while it was still a draft | Safe to re-run the `publish` job only: `gh run rerun "$RUN" --job "$(gh run view "$RUN" --json jobs --jq '.jobs[] \| select(.name=="publish release") \| .databaseId')"`. Confirm with `gh release view "$TAG" --json isDraft` first — a draft may still take assets. |
| `notify-tap`: `HOMEBREW_TAP_TOKEN is not set` or `tap dispatch failed` | Add the secret (`gh secret set HOMEBREW_TAP_TOKEN`), then re-run only that job (command below). The step only dispatches, so re-running is safe. |
| `clean-install` red | The published assets or `install.sh` at the tag are broken; the release is already public. Re-run the gate alone: `gh workflow run clean-install.yml -f tag="$TAG"`. If the assets are wrong, cut the next patch. |
| `brew install` red (weekly or dispatch) | The tap does not carry a working formula. Check the tap PR and its `Verify tap` run. If the formula for that version never lands, fix `packaging/homebrew/Formula/vibe-kit.rb.in` and cut a patch; the tag's render cannot be edited. |
| Tap still on the previous version minutes after a green release | Normal: the tap opens an auto-merge PR and lands it after `Verify tap`. Do not re-run the release. |
| Renderer: `is N characters (Homebrew rejects over 118)` | Wrap the line in the template, run `bash tests/release-homebrew.sh`, cut the next patch. |
| `brew upgrade` says the latest is already installed, or `vibe` is the old version | `brew update` first, then `brew upgrade vibe-kit`; then `command -v vibe` to find a shadowing `~/.cargo/bin/vibe`. |

### Re-running only the tap notify

Idempotent: it sends the same dispatch again.

```bash
RUN=$(gh run list --workflow=release.yml --limit 1 --json databaseId --jq '.[0].databaseId')
gh run rerun "$RUN" --job "$(gh run view "$RUN" --json jobs \
  --jq '.jobs[] | select(.name=="notify the Homebrew tap") | .databaseId')"
```

