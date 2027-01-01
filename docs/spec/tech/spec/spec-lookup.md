---
type: tech
applies:
  - "crates/vibe-spec/src/lookup.rs"
  - "crates/vibe-spec/src/tidy.rs"
  - "crates/vibe-core/src/scope.rs"
updated: 2026-12-31
---

# Spec lookup

Back to [Spec Framework — Tech](../spec.md).

`vibe spec for <path>... [--json]` and the MCP tool `spec_for {paths}` list the notes that cover some paths ([D55](../../decisions/d55-two-spec-tools-with-ops.md)). Both read the selected store and write nothing.

## Matching

`code:` says what a note describes, `applies:` what a rule governs. `vibe_core::scope::covers` matches both, against paths relative to the project root. That root is the folder that owns the spec root, as in `check-drift`, so it may lie below the Git top level. For a global-first store it is the code checkout.

- An entry without `*` or `?` is a file or a folder prefix that ends at `/`, so `src/bill` does not cover `src/billing/x.rs`.
- Any other entry is a `vibe_core::glob` glob over the whole path. An entry `x/**` also covers the folder `x`.
- A leading `./` or `/` and a trailing `/` change nothing. An empty entry covers nothing.

## Arguments

A path need not exist. In `vibe spec for` a relative one starts at the current directory inside the project, else at the project root. In `spec_for` it always starts at the project root, wherever the server runs. Backslashes, `./`, a trailing `/` and `..` are normalised. An empty path, the project root or a path outside the project is refused (`invalid_lookup_path`, exit 2).

## Order

1. Each matched context's `README.md`, then its capabilities, which inherit its `code:`. A shared file lists every owning context.
2. The other matched notes: exact files, then more literal leading segments. Entries that start with `**` come last.
3. `product.md` and `tech.md`, matched `always`.
4. The decisions and concepts that the notes of 1 and 2 link, matched `linked from <note>`.

A path that no context covers is reported as `no context owns this path`, also when a broader note matches it or the tree has no `contexts/`.

A text line is `<note path> — <title> (<matched>)`. The note path is relative to the project root, or absolute for a store outside it. The title is the first `# ` heading, else the folder of a `README.md`, else the file name. The JSON answer is [Spec JSON v1](../contracts/contracts-spec-json.md) `for`.

## Dead entries and tidy

An entry is dead when it covers no `git ls-files` path, so an untracked file does not count and a submodule is one path. `check-drift` and `tidy` use one function for it. Notes under `archive/`, `quick/`, `templates/` and `features/` are not checked: a feature may name code that is not built yet.

`vibe spec tidy [--json]` reports what is stale and writes nothing. It has no MCP tool and exits 0 whenever it could read the tree.

- Files per folder, `.` for the root; `archive/` is left out.
- Tiny notes: kind notes with at most 5 non-blank body lines, headings and frontmatter not counted.
- Duplicates: one `### Requirement:` title in two places, or two kind notes with the same body. Feature docs are left out, because they restate the requirements they change.
- Superseded: a decision whose `# ` heading or bold opening says `superseded`.
- Dead `code:` and `applies:` entries. Without Git, or for a stored branch that no checkout has open, it adds a `dead_paths_skipped` diagnostic.

It compares text only. Judging what two notes mean is not its job. The JSON answer is [Spec JSON v1](../contracts/contracts-spec-json.md) `tidy`.
