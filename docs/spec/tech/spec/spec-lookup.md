---
type: tech
applies:
  - "crates/vibe-spec/src/lookup.rs"
  - "crates/vibe-core/src/scope.rs"
updated: 2026-12-31
---

# Spec lookup

Back to [Spec Framework — Tech](../spec.md).

`vibe spec for <path>... [--json]` and the MCP tool `spec_for {paths}` list the notes that cover some paths ([D55](../../decisions/d55-two-spec-tools-with-ops.md)). Both read the selected store and write nothing.

## Matching

`code:` says what a note describes, `applies:` what a rule governs. `vibe_core::scope::covers` matches both, against paths relative to the project root.

- An entry without `*` or `?` is a file or a folder prefix that ends at `/`, so `src/bill` does not cover `src/billing/x.rs`.
- Any other entry is a `vibe_core::glob` glob over the whole path.
- A leading `./` or `/` and a trailing `/` change nothing. An empty entry covers nothing.

## Arguments

A path need not exist. A relative one starts at the current directory inside the checkout, else at the project root. Backslashes, `./`, a trailing `/` and `..` are normalised. An empty path, the project root or a path outside the project is refused (`invalid_lookup_path`, exit 2).

## Order

1. Each matched context's `README.md`, then its capabilities, which inherit its `code:`. A shared file lists every owning context.
2. The other matched notes: exact files, then more literal leading segments. Entries that start with `**` come last.
3. `product.md` and `tech.md`, matched `always`.
4. The decisions and concepts that the notes of 1 and 2 link, matched `linked from <note>`.

A path that no context covers is reported as `no context owns this path`, also when a broader note matches it or the tree has no `contexts/`.

A text line is `<note path> — <title> (<matched>)`. The note path is relative to the project root, or absolute for a store outside it. The title is the first `# ` heading, else the folder of a `README.md`, else the file name. The JSON answer is [Spec JSON v1](../contracts/contracts-spec-json.md) `for`.
