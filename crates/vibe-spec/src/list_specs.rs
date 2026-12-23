//! `vibe-spec list-specs` — port of `spec/scripts/list-specs.sh`
//! (byte-identical; arguments are ignored, as the original ignores them,
//! except `-h`/`--help`).
use std::path::Path;

use crate::root::{Miss, Root};
use crate::text::{lines, md_files, name_of, remove_first, sub_dirs};

const USAGE: &str =
    "Usage: vibe-spec list-specs\n\nList spec files with type and scope. Takes no arguments.\n";

/// Runs the command.
pub fn run(
    cx: &crate::api::Execution<'_>,
    found: &Result<Root, Miss>,
    args: &[String],
) -> (u8, Vec<u8>) {
    if crate::wants_help(args) {
        return (0, USAGE.as_bytes().to_vec());
    }
    let root = match found {
        Ok(root) => root,
        Err(Miss::NotFound) => {
            diag!(
                cx,
                "vibe-spec list-specs: WARN: no spec root (searched docs/spec/ and the legacy root up to .git). Run: vibe-spec init"
            );
            return (0, Vec::new());
        }
        Err(miss) => {
            diag!(cx, "{}", miss.message());
            return (miss.code(), Vec::new());
        }
    };
    let specs = md_files(&root.dir);
    let feature_dirs = sub_dirs(&root.dir.join("features"));
    if specs.is_empty() && feature_dirs.is_empty() {
        return (
            0,
            format!("No spec files found in {}/\n", root.display()).into_bytes(),
        );
    }
    let mut out = Vec::new();
    for file in &specs {
        entry(&mut out, file, name_of(file).as_bytes());
    }
    if !feature_dirs.is_empty() {
        out.extend_from_slice(b"\n## Features\n");
        for dir in &feature_dirs {
            let feature = name_of(dir);
            out.extend(format!("\n### {feature}\n").bytes());
            let docs = md_files(dir);
            if docs.is_empty() {
                out.extend_from_slice(b"- (no docs)\n");
                continue;
            }
            for file in &docs {
                let display = format!("features/{feature}/{}", name_of(file));
                entry(&mut out, file, display.as_bytes());
            }
        }
    }
    (0, out)
}

/// `- <display> [<area>] (<type>: <scope>)`.
fn entry(out: &mut Vec<u8>, file: &Path, display: &[u8]) {
    let text = std::fs::read(file).unwrap_or_default();
    let ty = field(&text, b"type:", b"type: ");
    let scope = field(&text, b"scope:", b"scope: ");
    out.extend(cat!(
        "- ",
        display,
        " [",
        area(&name_of(file)),
        "] (",
        ty,
        ": ",
        scope,
        ")\n"
    ));
}

/// `grep -m1 "^<key>" | sed 's/<strip>//'`.
fn field(text: &[u8], key: &[u8], strip: &[u8]) -> Vec<u8> {
    lines(text)
        .into_iter()
        .find(|l| l.starts_with(key))
        .map(|l| remove_first(l, strip))
        .unwrap_or_default()
}

/// `area_from_name`.
fn area(name: &str) -> &'static str {
    match name {
        "design.md" => "design",
        "lessons.md" => "lessons",
        n if n == "product.md" || n.starts_with("product-") => "product",
        n if n == "tech.md" || n.starts_with("tech-") => "tech",
        n if n == "plan.md" || n.starts_with("plan-") => "plan",
        _ => "unknown",
    }
}

pub(crate) fn data(files: &crate::documents::Files) -> serde_json::Value {
    serde_json::json!({"documents":files.iter().filter(|(p,_)|p.starts_with("spec/")).map(|(p,text)|serde_json::json!({"path":p,"area":area(p.rsplit('/').next().unwrap_or_default()),"type":String::from_utf8_lossy(&field(text,b"type:",b"type: ")),"scope":String::from_utf8_lossy(&field(text,b"scope:",b"scope: "))})).collect::<Vec<_>>()})
}

pub(crate) fn render_files(files: &crate::documents::Files) -> Vec<u8> {
    let mut out = Vec::new();
    let mut previous = None;
    let mut entries: Vec<_> = files
        .iter()
        .filter(|(p, _)| p.starts_with("spec/"))
        .collect();
    entries.sort_by_key(|(p, _)| (p.starts_with("spec/features/"), p.as_str()));
    for (path, text) in entries {
        let rel = &path[5..];
        if rel.contains('/') && !rel.starts_with("features/") {
            continue;
        }
        if let Some(feature) = rel
            .strip_prefix("features/")
            .and_then(|p| p.split_once('/'))
            .map(|(f, _)| f)
            && previous.as_deref() != Some(feature)
        {
            if previous.is_none() {
                out.extend_from_slice(b"\n## Features\n");
            }
            out.extend(format!("\n### {feature}\n").bytes());
            previous = Some(feature.to_owned());
        }
        let name = rel.rsplit('/').next().unwrap_or_default();
        out.extend(cat!(
            "- ",
            rel,
            " [",
            area(name),
            "] (",
            field(text, b"type:", b"type: "),
            ": ",
            field(text, b"scope:", b"scope: "),
            ")\n"
        ));
    }
    out
}
