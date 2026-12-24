---
type: tech
applies:
  - "install.sh"
  - "scripts/package-release.sh"
  - "scripts/release/homebrew.sh"
  - "packaging/homebrew/**"
  - ".github/**"
updated: 2026-12-24
---

# Distribution

Per [D52](../../decisions/d52-one-product-four-concerns.md) the product ships one `vibe`
artifact: one release train. Tag `v<Cargo workspace version>[-<prerelease>]` (prerelease tags
publish as GitHub prereleases; the first is `v0.4.0-rc`). Hand-written matrix, not
cargo-dist (R25): its `.tar.xz` and per-asset checksum defaults contradict the asset
contract below. Targets: `{x86_64,aarch64}-apple-darwin`,
`{x86_64,aarch64}-unknown-linux-musl`. No Windows.

**Asset contract** (read by `install.sh`, written by `scripts/package-release.sh`):
`vibe-<ver>-<triple>.tar.gz` holds an executable `vibe` (and `LICENSE`) at the archive
root; `SHA256SUMS` is `sha256sum` format, one line per tarball. `<ver>` is the tag
without `v`. The latest release is found through `releases/latest/download/SHA256SUMS`,
not the GitHub API.

`scripts/package-release.sh` owns packaging (`<ver> <triple> <bin> <outdir>`, `--merge`,
`--version-of`, `--cargo-version`, `--plan`). The workflow calls it verbatim, so
`tests/release-package.sh` tests the same code.

`.github/workflows/release.yml`: `plan` validates the tag against `Cargo.toml`; a matrix
builds and packages; a merge job writes `SHA256SUMS`; publish runs only for a tag push or a
`workflow_dispatch` that sets `dry_run=false` for an existing tag.

`.github/workflows/clean-install.yml` is a **reusable** workflow: `release.yml` calls it with
`needs: publish`, so a failing gate fails the release run. The curl path on ubuntu and macos
without Rust: one-liner, `vibe install --all --dry-run`, `doctor`, a second install, `uninstall`.
The Homebrew install check is **not** a release job: the tap merges its formula through a
human-approved verify run minutes after publish, so an in-run wait can only red the run (it did,
v0.6.2 and v0.6.3). It runs in `weekly.yml` against `releases/latest`, and by dispatch.

`install.sh` never registers agents; `vibe install` does, and `vibe uninstall` reverses only
what it recorded ([installer](../../areas/installer.md)).

## Homebrew tap
The publish job notifies the tap, which renders `packaging/homebrew/render` at the tag. A missing
`HOMEBREW_TAP_TOKEN` or failed dispatch fails the step ([homebrew tap](rust-homebrew-tap.md)).

## CI

`ci.yml` jobs run `scripts/check.sh <name>`, picked by `scripts/changes.sh`; `ci` is required.

| Job | Runs |
|---|---|
| `spec` | strict validation and drift, with the validator built from this source |
| `lint` | fmt, clippy `-D warnings`, `cargo-deny` on the pinned 1.88 toolchain, shellcheck, actionlint |
| `test` | the workspace tests on stable Linux, plus the installer and release script suites |
| `test (macos)` | the same, only when OS-facing code or the build changed |
| `e2e` | `eval/probe` |
`weekly.yml`: OpenSpec validator, Homebrew install check, advisory audit.
