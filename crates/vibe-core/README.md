# vibe-core

The shared internal library every vibe tool builds on. It holds no tool vocabulary: no flow state names, no spec paths, no instruction channel names.

## Develop

```bash
cargo test -p vibe-core   # this crate's tests
task check   # from the repository root, what a pull request runs
```

## Layout

- Directory and environment resolution (`dirs.rs`).
- The shared error type and process exit codes (`error.rs`, `exit.rs`).
- Atomic file writes and filesystem helpers (`fs.rs`), plus glob matching over relative paths (`glob.rs`).
- Order-preserving JSON reading and writing (`json.rs`).
- The lock files used by the store, the spec and task workspaces (`lock.rs`).
- The managed-block grammar used to merge into `AGENTS.md` and host config (`markers.rs`).
- The files a shell command writes, read from its text for warnings (`shell.rs`).
- Scratch-directory handling for tests (`testscratch.rs`).

## Notes

`vibe`, `vibe-flow` and `vibe-spec` all depend on it; it depends on no sibling. It is internal only and is never published.

Part of [Vibe Kit](../../README.md); architecture is in the [tech spec](../../docs/spec/tech.md).
