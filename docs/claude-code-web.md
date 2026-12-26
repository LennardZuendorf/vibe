# Claude Code on the web

A web session starts in a fresh container, so the environment's setup script has to install vibe. The [README](../README.md) covers local installs.

1. From a local checkout, run `vibe install --claude --local` and commit the `AGENTS.md` and `CLAUDE.md` blocks it writes.
2. Paste one of the scripts below into the environment's setup script.
3. Allow these hosts in the environment's network settings: `github.com`, `objects.githubusercontent.com`, `release-assets.githubusercontent.com` and `raw.githubusercontent.com`. The build from `main` also needs `crates.io` and `static.crates.io`, which package registry access covers.

Both scripts write nothing into the repository and never block a session. Other cloud agents are not supported.

## Setup scripts

**Suggested: built from `main`, release as fallback.** You get fixes before they are released. The build takes a minute or two. If it fails, the newest release is installed, and if that fails too, Claude is told.

```bash
#!/bin/bash
# vibe built from main, or the latest release if the build fails. Never blocks the session.
log=/tmp/vibe-setup.log
export PATH="$HOME/.local/bin:$HOME/.cargo/bin:/opt/node22/bin:$PATH"
build_main() {
  cargo install --locked --force --git https://github.com/LennardZuendorf/vibe vibe --root "$HOME/.local"
}
release() {
  curl -fsSL https://raw.githubusercontent.com/LennardZuendorf/vibe/main/install.sh -o "$HOME/.vibe-install.sh" \
    && sh "$HOME/.vibe-install.sh"
}
if ! {
  { build_main || release; } \
    && vibe install --claude-cloud \
    && vibe --version
} >"$log" 2>&1; then
  mkdir -p "$HOME/.claude"
  echo "vibe failed to install in this container. Tell the user before starting work; details are in $log." >>"$HOME/.claude/CLAUDE.md"
fi
exit 0
```

**Latest release only.** Installs the newest release and nothing newer, in seconds.

```bash
#!/bin/bash
# vibe for Claude Code on the web. Never blocks the session.
if curl -fsSL https://raw.githubusercontent.com/LennardZuendorf/vibe/main/install.sh -o "$HOME/.vibe-install.sh" \
  && sh "$HOME/.vibe-install.sh"; then
  if "$HOME/.local/bin/vibe" install --help 2>&1 | grep -q -- '--claude-cloud'; then
    "$HOME/.local/bin/vibe" install --claude-cloud || echo "vibe: plugin step failed" >&2
  else
    echo "vibe: installed version predates --claude-cloud; plugin skipped" >&2
  fi
else
  echo "vibe: install failed; session continues without vibe" >&2
fi
exit 0
```

## Updates

The environment may keep the built container, so a new commit or release can take a while to reach your sessions. Saving the script again rebuilds it. To pin a release, pass `--version X.Y.Z` to `install.sh`.
