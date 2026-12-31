//! `spec tidy`: what is stale in the tree. It reports and writes nothing;
//! judging what two notes mean is not its job.
use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};

use crate::documents::Files;
use crate::layered::{Place, place};
use crate::text::{Fences, lines, lossy, trim_space};

/// A note with at most this many body lines is tiny.
const TINY_LINES: usize = 5;

/// The non-blank lines after the frontmatter.
fn body(text: &[u8]) -> Vec<&[u8]> {
    let mut all = lines(text).into_iter().peekable();
    if all.peek().is_some_and(|l| trim_space(l) == b"---") {
        all.next();
        all.by_ref().find(|l| trim_space(l) == b"---");
    }
    all.filter(|l| !trim_space(l).is_empty()).collect()
}

/// The lines of `body` outside code fences.
fn prose<'a>(body: &[&'a [u8]]) -> Vec<&'a [u8]> {
    let mut fences = Fences::new();
    body.iter().copied().filter(|l| !fences.skip(l)).collect()
}

/// A decision's title, its first `# ` heading or bold opening, says
/// `superseded`.
fn superseded(prose: &[&[u8]]) -> bool {
    let title = prose.iter().find_map(|line| {
        let line = trim_space(line);
        if line.starts_with(b"# ") {
            return Some(lossy(line));
        }
        let bold = line.strip_prefix(b"- ").unwrap_or(line);
        bold.strip_prefix(b"**").map(|rest| {
            lossy(rest)
                .split("**")
                .next()
                .unwrap_or_default()
                .to_owned()
        })
    });
    title.is_some_and(|t| t.to_ascii_lowercase().contains("superseded"))
}

/// The Spec JSON v1 `tidy` answer.
pub(crate) fn data(
    cx: &crate::api::Execution<'_>,
    project: Option<&Path>,
    spec_root: &Path,
    files: &Files,
) -> Value {
    let physical = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_owned());
    let root = physical(spec_root);
    let prefix = project.map_or_else(
        || Path::new("spec").to_owned(),
        |p| {
            root.strip_prefix(physical(p))
                .map_or_else(|_| root.clone(), Path::to_owned)
        },
    );
    let shown = |rel: &str| prefix.join(rel).to_string_lossy().replace('\\', "/");

    let notes: Vec<(&str, Place, &[u8])> = files
        .iter()
        .filter_map(|(logical, text)| {
            let rel = logical.strip_prefix("spec/")?;
            let parts: Vec<&str> = rel.split('/').collect();
            let hidden = parts.iter().any(|p| p.starts_with('.'));
            (!hidden && parts.first() != Some(&"archive")).then(|| {
                let place = place(&parts);
                (rel, place, text.as_slice())
            })
        })
        .collect();

    let mut folders: BTreeMap<&str, usize> = BTreeMap::new();
    let mut tiny = Vec::new();
    let mut requirements: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut bodies: BTreeMap<Vec<&[u8]>, Vec<String>> = BTreeMap::new();
    let mut old = Vec::new();
    for &(rel, place, text) in &notes {
        *folders
            .entry(rel.rsplit_once('/').map_or(".", |(dir, _)| dir))
            .or_default() += 1;
        // A feature's requirements are a pending change to the living ones.
        if matches!(place, Place::Feature | Place::Exempt) {
            continue;
        }
        let body = body(text);
        let prose = prose(&body);
        for line in &prose {
            if line.starts_with(b"### Requirement:") {
                requirements
                    .entry(lossy(trim_space(line)))
                    .or_default()
                    .push(shown(rel));
            }
        }
        let Place::Note(kind) = place else {
            continue;
        };
        let headings = prose.iter().filter(|l| l.starts_with(b"#")).count();
        if body.len() - headings <= TINY_LINES {
            tiny.push(shown(rel));
        }
        if kind == "decision" && superseded(&prose) {
            old.push(shown(rel));
        }
        if !body.is_empty() {
            bodies.entry(body).or_default().push(shown(rel));
        }
    }
    let duplicates: Vec<Value> = requirements
        .into_iter()
        .chain(
            bodies
                .into_values()
                .map(|files| ("same body".to_owned(), files)),
        )
        .filter(|(_, files)| files.len() > 1)
        .map(|(what, files)| json!({"what":what,"files":files}))
        .collect();

    let dead = crate::drift::dead_entries(
        cx,
        project,
        notes.iter().map(|(rel, _, text)| (*rel, *text)),
    );
    let skipped = dead.is_none();
    let dead: Vec<Value> = dead
        .unwrap_or_default()
        .into_iter()
        .map(|d| json!({"note":shown(&d.note),"key":d.key,"entry":d.entry}))
        .collect();
    let folders: Vec<Value> = folders
        .into_iter()
        .map(|(folder, files)| json!({"folder":folder,"files":files}))
        .collect();
    let mut out = json!({
        "v": 1,
        "root": prefix.to_string_lossy().replace('\\', "/"),
        "folders": folders,
        "tiny": tiny,
        "duplicates": duplicates,
        "superseded": old,
        "dead": dead,
    });
    if skipped {
        out["diagnostics"] = json!([crate::drift::dead_skipped()]);
    }
    out
}

/// One tab-separated line per finding.
pub(crate) fn text(data: &Value) -> String {
    let word = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let rows = |key: &str| data[key].as_array().cloned().unwrap_or_default();
    let mut out = String::new();
    for f in rows("folders") {
        out += &format!("folder\t{}\t{}\n", word(&f["folder"]), f["files"]);
    }
    for note in rows("tiny") {
        out += &format!("tiny\t{}\n", word(&note));
    }
    for d in rows("duplicates") {
        let files: Vec<String> = d["files"]
            .as_array()
            .into_iter()
            .flatten()
            .map(word)
            .collect();
        out += &format!("duplicate\t{}\t{}\n", word(&d["what"]), files.join("\t"));
    }
    for note in rows("superseded") {
        out += &format!("superseded\t{}\n", word(&note));
    }
    for d in rows("dead") {
        out += &format!(
            "dead\t{}\t{}\t{}\n",
            word(&d["note"]),
            word(&d["key"]),
            word(&d["entry"])
        );
    }
    for d in rows("diagnostics") {
        out += &format!("note\t{}\n", word(&d["message"]));
    }
    out
}
