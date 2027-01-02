//! `spec for <path>...`: the notes that cover a path. `code:` says what a note
//! describes, `applies:` what a rule governs; both match through
//! [`vibe_core::scope`].
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use vibe_core::scope::{Rank, covers};

use crate::SpecError;
use crate::documents::Files;
use crate::frontmatter::body_lines;
use crate::layered::{Place, clean_target, lexical, link_targets, place, skip_target};
use crate::text::{Fences, lossy, trim_space};

/// One lookup: the paths about to be read or changed.
#[derive(Clone, Debug)]
pub struct ForRequest {
    pub selector: crate::ContextSelector,
    pub paths: Vec<String>,
    /// Start relative paths at the runtime's cwd, not the project root.
    pub from_cwd: bool,
}

struct Note<'a> {
    place: Place,
    text: &'a [u8],
}

/// The notes of the tree by root-relative path.
type Notes<'a> = BTreeMap<&'a str, Note<'a>>;

fn invalid(message: String) -> SpecError {
    SpecError::new("invalid_lookup_path", message)
}

/// The folder a relative argument starts from: `cwd` inside this checkout,
/// else the project root (another checkout, or a nested worktree).
pub(crate) fn base(cwd: &Path, project: &Path) -> PathBuf {
    let cwd = physical(cwd);
    let inside = cwd.starts_with(project)
        && cwd
            .ancestors()
            .take_while(|d| *d != project)
            .all(|d| !d.join(".git").exists());
    if inside { cwd } else { project.to_owned() }
}

/// `arg` relative to the project root with `/` separators.
pub(crate) fn relative(base: &Path, project: &Path, arg: &str) -> Result<String, SpecError> {
    let path = arg.replace('\\', "/");
    if path.is_empty() {
        return Err(invalid("a path is empty".into()));
    }
    let joined = lexical(&base.join(&path));
    // Resolve symlinks before deciding what is inside the project. A link
    // inside the project (`src/link -> src/billing`) must be looked up as its
    // target, and a link that leaves the project must be refused. A path that
    // does not exist yet keeps its lexical form: `future_physical` canonicalises
    // the nearest existing ancestor and re-appends the rest.
    let physical = crate::storage::future_physical(&joined).unwrap_or_else(|_| joined.clone());
    let inside = physical.strip_prefix(project).ok().map(Path::to_owned);
    let Some(inside) = inside else {
        return Err(invalid(format!("'{arg}' is outside the project")));
    };
    let parts: Vec<_> = inside
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect();
    if parts.is_empty() {
        return Err(invalid(format!(
            "'{arg}' is the project root; name files or folders in it"
        )));
    }
    Ok(parts.join("/"))
}

/// The best rank of any entry on any path, and the entries that hit.
fn hit(entries: &[String], paths: &[String]) -> Option<(Rank, Vec<String>)> {
    let mut best: Option<Rank> = None;
    let mut matched = Vec::new();
    for entry in entries {
        let Some(rank) = paths.iter().filter_map(|p| covers(entry, p)).min() else {
            continue;
        };
        best = Some(best.map_or(rank, |b| b.min(rank)));
        if !matched.contains(entry) {
            matched.push(entry.clone());
        }
    }
    best.map(|rank| (rank, matched))
}

fn entries(text: &[u8]) -> Vec<String> {
    crate::frontmatter::parse(text).map_or_else(Vec::new, |fm| {
        let mut all = fm.paths("code");
        all.extend(fm.paths("applies"));
        all
    })
}

/// The first `# ` heading, else the folder of a README, else the file stem.
fn title(rel: &str, text: &[u8]) -> String {
    let mut fences = Fences::new();
    for line in body_lines(text) {
        if !fences.skip(line)
            && let Some(heading) = line.strip_prefix(b"# ")
            && !trim_space(heading).is_empty()
        {
            return lossy(trim_space(heading));
        }
    }
    let mut parts = rel.rsplit('/');
    let name = parts.next().unwrap_or(rel);
    match parts.next() {
        Some(folder) if name == "README.md" => folder.to_owned(),
        _ => name.strip_suffix(".md").unwrap_or(name).to_owned(),
    }
}

fn folder(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// The note a link in `from` points to.
fn linked<'a>(
    notes: &Notes<'a>,
    project: &Path,
    root: &Path,
    from: &str,
    raw: &[u8],
) -> Option<&'a str> {
    let target = clean_target(raw);
    if skip_target(&target) {
        return None;
    }
    let target = lossy(&target);
    let path = lexical(&match target.strip_prefix('/') {
        Some(absolute) => project.join(absolute),
        None => root.join(folder(from)).join(&target),
    });
    let inside = path.strip_prefix(root).ok()?.to_str()?.replace('\\', "/");
    let readme = format!("{inside}/README.md");
    notes
        .get_key_value(inside.as_str())
        .or_else(|| notes.get_key_value(readme.as_str()))
        .map(|(rel, _)| *rel)
}

/// `p` with symlinks resolved, or as given when it cannot be.
pub(crate) fn physical(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_owned())
}

/// The strings of a JSON array.
pub(crate) fn words(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

/// The Spec JSON v1 `for` answer.
pub(crate) fn data(
    cwd: &Path,
    project: &Path,
    spec_root: &Path,
    files: &Files,
    args: &[String],
) -> Result<Value, SpecError> {
    let (project, root) = (physical(project), physical(spec_root));
    let base = base(cwd, &project);
    let mut paths: Vec<String> = Vec::new();
    for arg in args {
        let path = relative(&base, &project, arg)?;
        if !paths.contains(&path) {
            paths.push(path);
        }
    }

    let notes: Notes<'_> = files
        .iter()
        .filter_map(|(logical, text)| {
            let rel = logical.strip_prefix("spec/")?;
            let parts: Vec<&str> = rel.split('/').collect();
            let place = place(&parts);
            let listed = matches!(place, Place::Hub | Place::Note(_) | Place::PartHub);
            (listed && !parts.iter().any(|p| p.starts_with('.')))
                .then_some((rel, Note { place, text }))
        })
        .collect();

    let mut contexts = Vec::new();
    let mut others = Vec::new();
    let mut unowned: BTreeSet<&String> = paths.iter().collect();
    for (&rel, note) in &notes {
        if matches!(note.place, Place::Hub | Place::Note("capability")) {
            continue;
        }
        let entries = entries(note.text);
        let found = hit(&entries, &paths);
        if note.place == Place::Note("context") {
            unowned.retain(|path| !entries.iter().any(|e| covers(e, path).is_some()));
            contexts.extend(found.map(|(rank, matched)| (rank, rel, matched)));
        } else {
            others.extend(found.map(|(rank, matched)| (rank, rel, matched)));
        }
    }
    contexts.sort();
    others.sort();

    let mut listed: Vec<(&str, Vec<String>)> = Vec::new();
    for (_, readme, matched) in contexts {
        listed.push((readme, matched.clone()));
        listed.extend(
            notes
                .iter()
                .filter(|(rel, note)| {
                    note.place == Place::Note("capability") && folder(rel) == folder(readme)
                })
                .map(|(rel, _)| (*rel, matched.clone())),
        );
    }
    listed.extend(others.into_iter().map(|(_, rel, matched)| (rel, matched)));
    let described = listed.len();
    for hub in ["product.md", "tech.md"] {
        if notes.contains_key(hub) {
            listed.push((hub, vec!["always".into()]));
        }
    }

    let prefix = root.strip_prefix(&project).unwrap_or(&root);
    let shown = |rel: &str| prefix.join(rel).to_string_lossy().replace('\\', "/");
    let mut links: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for &(from, _) in listed.iter().take(described) {
        for raw in link_targets(notes[from].text) {
            let Some(to) = linked(&notes, &project, &root, from, &raw) else {
                continue;
            };
            if !matches!(notes[to].place, Place::Note("decision" | "concept"))
                || listed.iter().any(|(rel, _)| *rel == to)
            {
                continue;
            }
            let why = format!("linked from {}", shown(from));
            let whys = links.entry(to).or_default();
            if !whys.contains(&why) {
                whys.push(why);
            }
        }
    }
    listed.extend(links);

    let rows: Vec<Value> = listed
        .into_iter()
        .map(|(rel, matched)| {
            json!({"path":shown(rel),"title":title(rel, notes[rel].text),"matched":matched})
        })
        .collect();
    let unowned: Vec<&String> = paths.iter().filter(|p| unowned.contains(p)).collect();
    Ok(json!({"v":1,"paths":paths,"notes":rows,"unowned":unowned}))
}

/// One line per note, then each path no context owns.
pub(crate) fn text(data: &Value) -> String {
    let word = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let mut out = String::new();
    for note in data["notes"].as_array().into_iter().flatten() {
        out += &format!(
            "{} — {} ({})\n",
            word(&note["path"]),
            word(&note["title"]),
            words(&note["matched"]).join(", ")
        );
    }
    for path in words(&data["unowned"]) {
        out += &format!("no context owns this path: {path}\n");
    }
    out
}
