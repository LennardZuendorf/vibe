---
type: tech
applies:
  - "packaging/homebrew/**"
  - "scripts/release/homebrew.sh"
  - "scripts/check-brew-install.sh"
  - "tests/release-homebrew.sh"
  - ".github/workflows/weekly.yml"
updated: 2026-12-25
---

# Homebrew Tap

One stable CLI formula, published into the shared tap `LennardZuendorf/homebrew-tap`
(`brew install LennardZuendorf/tap/vibe-kit`). No cask: vibe ships one binary.

## Publish

Vibe does not push to the tap: every stable release reaches it with no manual step, and the notification is the only trigger (no polling). After the GitHub release is public, for stable tags only, the
`release` workflow's `notify-tap` job calls the tap's shared
`LennardZuendorf/homebrew-tap/.github/workflows/notify.yml@main` with `HOMEBREW_TAP_TOKEN`: one
`repository_dispatch` (`event_type=release`) for this repository, no wait. The tap's reconciler
runs `packaging/homebrew/render <release-dir> <out-dir>` at the tag (all release assets in, `Formula/vibe-kit.rb` out; no network, no token, non-zero on error) in a job without a secret, style-checks and validates the output, and merges its
own PR after `Verify tap`, minutes after publish. The token is meant to be a fine-grained one for the tap alone (Contents and Pull requests, read and write). A missing token or failed dispatch fails the job;
re-run that job alone: a full re-run stops at `publish` and skips it. Published releases are
immutable: `publish` refuses to upload to one, since rebuilt bytes under v0.6.2 broke every pinned
`sha256`. `scripts/release/homebrew.sh` stays the engine (`SHA256SUMS` re-verified, version from
the tag, no prerelease without `--allow-prerelease`); `tests/release-homebrew.sh` pins the notify job and runs the publish step against a stub `gh`.

## Tap ownership

The tap is shared; its checker refuses stray files and any package whose homepage names another
project. Vibe writes exactly one file there, which `tests/release-homebrew.sh` asserts:

| Path | Owner |
|---|---|
| `Formula/vibe-kit.rb` | vibe (rendered from `packaging/homebrew/Formula/vibe-kit.rb.in`) |
| `packages.json`, `README.md`, `scripts/`, `.github/` | the tap |
| `Formula/shards-cli.rb`, `Casks/shards.rb` | shards |

The tap never moves to an older version: it takes only stable `releases/latest` and rejects an older version, a removal, or a changed URL or checksum at the same version, so pulling a release does not roll the formula back. It relies on two owner settings: auto-merge allowed, and `verify` as a required check.

## Prove the install

The tap's own workflow proves the tap parses and packages install; it cannot prove *this
repository's release*. `scripts/check-brew-install.sh` does, in `weekly.yml` — against
`releases/latest`, plus dispatch, never a job of the release run: the tap's merge is
gated on its own verify run, so an in-run wait only reds the release. It taps from nothing, confirms the tap
carries that version and loads on every OS and arch (`brew readall` — homebrew-tap#5/#6), installs
`<tap>/vibe-kit`, asserts `vibe --version` and the aliases, `brew test`, then a clean uninstall.
Version resolved, never a literal; `TAP_URL` proves it can fail.

## Formula

Four `url`/`sha256` pairs: macOS arm64/Intel, Linux arm64/Intel from the static musl tarballs.
`bin.install "vibe"` plus `bin.install_symlink` for `vibe-spec`, `vibe-flow` and `vibekit`,
matching `install.sh`. `test do` asserts `vibe --version` equals `vibe <version>` (a build
revision suffix is allowed) and that the aliases resolve to `bin/vibe`; the tap's own workflow
runs `ruby -c`, `brew style`, `brew audit --strict` and that test on every platform it names.
