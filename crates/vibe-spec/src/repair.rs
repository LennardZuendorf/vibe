//! A narrow deterministic repair: one local Markdown link to an exact Git rename.
use crate::{Runtime, SpecContext, StorageMode, format, git, layered, text};
use std::ops::Range;
use std::path::{Path, PathBuf};

struct Link<'a> {
    path: &'a str,
    anchor: Option<&'a str>,
    span: Range<usize>,
}

// Skip syntax whose link interpretation would need more than the pilot parser.
fn links(source: &str, body: usize) -> Result<Vec<Link<'_>>, String> {
    let mut offset = body;
    let mut fences = text::Fences::new();
    let mut comment = false;
    let mut inline = None;
    let mut links = Vec::new();
    for line in source[body..].split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        if fences.skip(line.trim_end_matches(['\r', '\n']).as_bytes()) {
            continue;
        }
        let trimmed = line.trim_start();
        if comment || line.contains("<!--") {
            comment = line
                .rfind("<!--")
                .is_some_and(|open| !line[open..].contains("-->"))
                || (comment && !line.contains("-->"));
            continue;
        }
        if trimmed.starts_with('<') {
            return Err("raw HTML may change how this document's links are parsed".into());
        }
        let masked = mask_code(line, &mut inline);
        if line.starts_with([' ', '\t'])
            || trimmed.starts_with('>')
            || line.contains(['\\', '<', '>'])
        {
            continue;
        }
        let masked = std::str::from_utf8(&masked).map_err(|_| "ambiguous inline code")?;
        let mut tail = masked;
        while let Some(open) = tail.find("](") {
            let at = line.len() - tail.len() + open;
            let name = masked[..at].rsplit_once('[');
            tail = &tail[open + 2..];
            let Some(end) = tail.find(')') else { break };
            let raw = &line[at + 2..at + 2 + end];
            let target = raw.split_ascii_whitespace().next().unwrap_or("");
            if !raw.starts_with(target) || !tail[..end].starts_with(target) {
                tail = &tail[end + 1..];
                continue;
            }
            if raw != target {
                let title = raw[target.len()..].trim();
                if !(title.starts_with('"') && title.ends_with('"')
                    || title.starts_with('\'') && title.ends_with('\''))
                {
                    tail = &tail[end + 1..];
                    continue;
                }
            }
            tail = &tail[end + 1..];
            if name.is_none_or(|(prefix, label)| {
                prefix.ends_with('!') || label.is_empty() || label.contains(']')
            }) {
                continue;
            }
            let (path, anchor) = target
                .split_once('#')
                .map_or((target, None), |(path, frag)| (path, Some(frag)));
            if path.starts_with('/')
                || !path.ends_with(".md")
                || !path
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
            {
                continue;
            }
            links.push(Link {
                path,
                anchor,
                span: start + at + 2..start + at + 2 + path.len(),
            });
        }
    }
    Ok(links)
}

fn mask_code(line: &str, inline: &mut Option<usize>) -> Vec<u8> {
    let source = line.as_bytes();
    let mut masked = source.to_vec();
    let mut i = 0;
    while i < source.len() {
        if source[i] == b'`' {
            let count = source[i..].iter().take_while(|&&b| b == b'`').count();
            if *inline == Some(count) {
                *inline = None;
            } else if inline.is_none() {
                *inline = Some(count);
            }
            masked[i..i + count].fill(b' ');
            i += count;
        } else {
            if inline.is_some() {
                masked[i] = b' ';
            }
            i += 1;
        }
    }
    masked
}

struct Delta<'a> {
    mode: &'a str,
    blob: &'a str,
    path: &'a str,
    change: &'a str,
}

fn changes(out: &[u8]) -> Result<Vec<Delta<'_>>, String> {
    let raw = std::str::from_utf8(out).map_err(|_| "Git rename paths are not UTF-8")?;
    let fields: Vec<_> = raw.split_terminator('\0').collect();
    if !fields.len().is_multiple_of(2) {
        return Err("unrecognized Git rename evidence".into());
    }
    fields
        .chunks_exact(2)
        .map(|pair| {
            let header: Vec<_> = pair[0].split_ascii_whitespace().collect();
            let [old_mode, new_mode, old_blob, new_blob, change] = header.as_slice() else {
                return Err("unrecognized Git rename evidence".into());
            };
            let (mode, blob) = if *change == "D" {
                (old_mode.strip_prefix(':').unwrap_or(""), *old_blob)
            } else {
                (*new_mode, *new_blob)
            };
            Ok(Delta {
                mode,
                blob,
                path: pair[1],
                change,
            })
        })
        .collect()
}

fn rename(runtime: &Runtime, root: &Path, old: &str) -> Result<(PathBuf, Vec<u8>), String> {
    let mut clean = git::context_runtime(runtime);
    clean.env.insert("GIT_OPTIONAL_LOCKS".into(), "0".into());
    clean.env.insert("GIT_NO_LAZY_FETCH".into(), "1".into());
    let cx = crate::api::Execution::new(&clean);
    let transact = [["--cached", "HEAD"], ["HEAD^", "HEAD"]];
    let mut candidate = None;
    for (index, range) in transact.into_iter().enumerate() {
        let mut args = vec![
            "--no-replace-objects",
            "diff",
            "--raw",
            "-z",
            "--no-abbrev",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
        ];
        args.extend(range);
        args.push("--");
        let Some(raw) = git::git(&cx, root, &args) else {
            if index == 0 {
                return Err("Git index or HEAD evidence is unavailable".into());
            }
            continue;
        };
        let delta = changes(&raw)?;
        let Some(deleted) = delta.iter().find(|f| f.change == "D" && f.path == old) else {
            continue;
        };
        let same_version = |f: &&Delta<'_>| f.blob == deleted.blob;
        let mut added = delta
            .iter()
            .filter(|f| f.change == "A")
            .filter(same_version);
        let duplicate_source = delta
            .iter()
            .filter(|f| f.change == "D")
            .filter(same_version)
            .count()
            != 1;
        let Some(dest) = added.next() else {
            return Err("no matching exact-content Git rename".into());
        };
        if duplicate_source
            || added.next().is_some()
            || candidate.is_some()
            || !matches!(deleted.mode, "100644" | "100755")
            || deleted.mode != dest.mode
        {
            return Err("ambiguous or incompatible Git rename".into());
        }
        let tracked = git::git(
            &cx,
            root,
            &["ls-files", "--stage", "-z", "--", old, dest.path],
        )
        .ok_or("cannot verify the staged rename entries")?;
        let expected = format!("{} {} 0\t{}\0", dest.mode, dest.blob, dest.path);
        if tracked != expected.as_bytes() {
            return Err("the current index does not agree with the exact rename".into());
        }
        let bytes = git::git(
            &cx,
            root,
            &["--no-replace-objects", "cat-file", "blob", deleted.blob],
        )
        .ok_or("cannot retrieve the original Git blob")?;
        candidate = Some((root.join(dest.path), bytes));
    }
    candidate.ok_or_else(|| "no unique staged or latest-commit exact Git rename".into())
}

fn same_anchor(bytes: &[u8], anchor: &str) -> bool {
    if anchor.is_empty()
        || !anchor
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return false;
    }
    let Ok((source, eol)) = format::native(bytes) else {
        return false;
    };
    let Ok(body) = format::frontmatter_end(source, eol) else {
        return false;
    };
    let mut fences = text::Fences::new();
    let mut matches = 0;
    for line in source[body..].lines() {
        if fences.skip(line.as_bytes()) {
            continue;
        }
        let heading = line.trim_start_matches(' ');
        if line.len() - heading.len() > 3 {
            continue;
        }
        // HTML anchors, Setext headings and inline markup need renderer-specific proof.
        if heading.contains('<')
            || (!heading.is_empty() && heading.bytes().all(|b| b == b'='))
            || (!heading.is_empty() && heading.bytes().all(|b| b == b'-'))
        {
            return false;
        }
        let level = heading.bytes().take_while(|&b| b == b'#').count();
        if !(1..=6).contains(&level) {
            continue;
        }
        if let Some(title) = heading[level..].strip_prefix([' ', '\t']) {
            let title = title.trim();
            let plain = title.trim_end_matches('#');
            let title = if plain.ends_with(' ') {
                plain.trim_end()
            } else {
                title
            };
            if !title
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b" -".contains(&b))
            {
                return false;
            }
            if title.to_ascii_lowercase().replace(' ', "-") == anchor {
                matches += 1;
            }
        }
    }
    matches == 1
}

fn relative(from: &Path, target: &Path) -> PathBuf {
    let common = from
        .components()
        .zip(target.components())
        .take_while(|(a, b)| a == b)
        .count();
    let mut path = PathBuf::new();
    for _ in from.components().skip(common) {
        path.push("..");
    }
    path.extend(target.components().skip(common));
    path
}

pub(crate) fn plan(
    runtime: &Runtime,
    context: &SpecContext,
    path: &Path,
    bytes: &[u8],
) -> Result<Vec<u8>, String> {
    let (source, eol) = format::native(bytes)?;
    let parent = path.parent().ok_or("path has no parent")?;
    let body = format::frontmatter_end(source, eol)?;
    let mut broken = Vec::new();
    for link in links(source, body)? {
        let resolved = layered::lexical(&parent.join(link.path));
        if !resolved.starts_with(&context.spec_root) {
            continue;
        }
        match std::fs::symlink_metadata(&resolved) {
            Ok(_) => (),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => broken.push((link, resolved)),
            Err(err) => return Err(format!("cannot inspect the link target: {err}")),
        }
    }
    let [(link, old)] = broken.as_slice() else {
        return if broken.is_empty() {
            Ok(bytes.to_vec())
        } else {
            Err("more than one broken local link needs manual repair".into())
        };
    };
    let technical_note = path
        .strip_prefix(&context.spec_root)
        .is_ok_and(|rel| rel.starts_with("tech"));
    if context.mode != StorageMode::RepoFirst
        || !technical_note
        || source
            .lines()
            .any(|line| line.trim_start().starts_with("### Requirement:"))
    {
        return Err(
            "protected document or unavailable repo-first Git proof; repair manually".into(),
        );
    }
    let root = context.require_code().map_err(|e| e.to_string())?;
    let old_name = old
        .strip_prefix(root)
        .ok()
        .and_then(Path::to_str)
        .ok_or("original target is outside the Git checkout")?
        .replace('\\', "/");
    crate::registry::confined(&context.spec_root, old).map_err(|err| err.to_string())?;
    let (destination, original) = rename(runtime, root, &old_name)?;
    let (current, _) = format::read_regular(&context.spec_root, &destination)?;
    if current != original || destination.extension().and_then(|s| s.to_str()) != Some("md") {
        return Err("renamed destination is changed or is not Markdown".into());
    }
    if link
        .anchor
        .is_some_and(|anchor| !same_anchor(&current, anchor))
    {
        return Err("the link anchor cannot be proven unchanged".into());
    }
    let replacement = relative(parent, &destination)
        .to_str()
        .ok_or("destination is not UTF-8")?
        .replace('\\', "/");
    if !replacement
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
    {
        return Err("the new link needs manual Markdown escaping".into());
    }
    let mut candidate = source.to_owned();
    candidate.replace_range(link.span.clone(), &replacement);
    Ok(candidate.into_bytes())
}
