//! `vibe-spec check-drift` — port of the former `check-drift.sh` (F18,
//! P3c-R3). For a `.spec` root the output is the original script's, byte for byte: // literal
//! stdout carries only the final OK line, everything else goes to stderr.
//! Paths print relative to the project through `Root::display()`.
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use vibe_core::exit;
use vibe_core::scope::covers;

use crate::frontmatter;
use crate::layered::{Place, place};
use crate::root::{Miss, Root};
use crate::text::{find, lines, lossy, name_of, walk_all};

/// Command options.
pub struct Options {
    /// Superpowers artifacts are errors, not warnings (D46).
    pub pre_merge: bool,
    /// Print Spec JSON v1 `check-drift` instead of text.
    pub json: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sev {
    Error,
    Warning,
    Note,
}

struct Event {
    sev: Sev,
    id: &'static str,
    msg: Vec<u8>,
    file: Option<String>,
}

fn event(sev: Sev, id: &'static str, msg: Vec<u8>, file: Option<String>) -> Event {
    Event { sev, id, msg, file }
}

/// The original's `find_repo_root`, from the cwd: the nearest ancestor (not
/// `/`) holding `docs/spec/`, the legacy root or `.git`, else the cwd.
fn marker_root(cwd: &Path) -> PathBuf {
    let mut d = Some(cwd);
    while let Some(dir) = d {
        if dir.parent().is_none() {
            break;
        }
        if dir.join("docs/spec").is_dir()
            || dir.join(crate::literal::LEGACY).is_dir()
            || dir.join(".git").exists()
        {
            return dir.to_path_buf();
        }
        d = dir.parent();
    }
    cwd.to_path_buf()
}

/// `grep -E '[0-9]+ (passing|passed|assertions|green)'` on one line.
fn hand_count(line: &[u8]) -> bool {
    line.windows(2).enumerate().any(|(i, w)| {
        w.first().is_some_and(u8::is_ascii_digit)
            && w.get(1) == Some(&b' ')
            && line.get(i + 2..).is_some_and(|rest| {
                [&b"passing"[..], b"passed", b"assertions", b"green"]
                    .iter()
                    .any(|word| rest.starts_with(word))
            })
    })
}

// A symlinked spec root is scanned; the original's `find` without -H skips it
// (P3c Task 3 ruling: counts there are still drift).
/// `find "$SPEC_DIR" -type f -name '*.md' -not -path "$SPEC_DIR/archive/*"`,
/// as paths relative to the root, sorted. Dot files count; symlinks do not.
/// An unreadable directory is returned as `(shown path, error)`, never skipped.
fn count_targets(dir: &Path, shown: &str) -> (Vec<String>, Vec<(String, std::io::Error)>) {
    fn walk(
        dir: &Path,
        prefix: &str,
        shown: &str,
        out: &mut Vec<String>,
        errs: &mut Vec<(String, std::io::Error)>,
    ) {
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) => {
                errs.push((format!("{shown}/{}", prefix.trim_end_matches('/')), e));
                return;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    errs.push((format!("{shown}/{}", prefix.trim_end_matches('/')), e));
                    continue;
                }
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = format!("{prefix}{name}");
            let meta = match std::fs::symlink_metadata(entry.path()) {
                Ok(meta) => meta,
                Err(e) => {
                    errs.push((format!("{shown}/{rel}"), e));
                    continue;
                }
            };
            if meta.is_dir() {
                if rel != "archive" {
                    walk(&entry.path(), &format!("{rel}/"), shown, out, errs);
                }
            } else if meta.is_file() && name.ends_with(".md") {
                out.push(rel);
            }
        }
    }
    let mut out = Vec::new();
    let mut errs = Vec::new();
    walk(dir, "", shown, &mut out, &mut errs);
    out.sort();
    (out, errs)
}

/// Reads a file that feeds the verdict. NotFound reads as empty (the file
/// vanished after the `is_file` check); any other error is an ERROR finding.
fn read_closed(path: &Path, shown: &str, ev: &mut Vec<Event>) -> Option<Vec<u8>> {
    match std::fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Vec::new()),
        Err(e) => {
            ev.push(unreadable(shown, &e));
            None
        }
    }
}

fn unreadable(shown: &str, e: &std::io::Error) -> Event {
    event(
        Sev::Error,
        "unreadable_input",
        cat!("cannot read ", shown, ": ", e.to_string()),
        Some(shown.to_string()),
    )
}

/// Runs the command.
pub fn run(
    cx: &crate::api::Execution<'_>,
    found: &Result<Root, Miss>,
    cwd: &Path,
    opts: &Options,
) -> (u8, Vec<u8>) {
    run_mode(cx, found, cwd, opts, false)
}
pub(crate) fn run_registered(
    cx: &crate::api::Execution<'_>,
    found: &Result<Root, Miss>,
    cwd: &Path,
    opts: &Options,
) -> (u8, Vec<u8>) {
    run_mode(cx, found, cwd, opts, true)
}
fn run_mode(
    cx: &crate::api::Execution<'_>,
    found: &Result<Root, Miss>,
    cwd: &Path,
    opts: &Options,
    managed: bool,
) -> (u8, Vec<u8>) {
    let root = match found {
        Ok(root) => root,
        Err(Miss::NotFound) if !opts.json => {
            diag!(
                cx,
                "check-drift: no .spec/ under {}; nothing to check.", // literal
                marker_root(cwd).to_string_lossy()
            );
            return (exit::OK, Vec::new());
        }
        Err(miss) => {
            diag!(cx, "{}", miss.message());
            return (miss.code(), Vec::new());
        }
    };
    let d = root.display();
    let (ev, skipped) = produce(
        cx,
        &root.dir,
        Some(&root.project),
        &root.project.join("docs/superpowers"),
        (&d, "docs/superpowers"),
        opts.pre_merge,
        managed,
    );
    finish(cx, &d, opts, ev, skipped)
}
fn finish(
    cx: &crate::api::Execution<'_>,
    d: &str,
    opts: &Options,
    ev: Vec<Event>,
    skipped: bool,
) -> (u8, Vec<u8>) {
    let errors = ev.iter().filter(|e| e.sev == Sev::Error).count();
    let warnings = ev.iter().filter(|e| e.sev == Sev::Warning).count();
    if opts.json {
        let findings: Vec<Value> = ev
            .iter()
            .filter(|e| e.sev != Sev::Note)
            .map(|e| {
                let mut f = json!({
                    "severity": if e.sev == Sev::Error { "error" } else { "warning" },
                    "message": lossy(&e.msg),
                });
                if let Some(file) = &e.file {
                    f["file"] = json!(file);
                }
                f
            })
            .collect();
        let mut v = json!({
            "v": 1,
            "root": d,
            "pre_merge": opts.pre_merge,
            "errors": errors,
            "warnings": warnings,
            "features": [],
            "findings": findings,
        });
        if skipped {
            v["diagnostics"] = json!([dead_skipped()]);
        }
        let code = if errors > 0 { exit::FINDINGS } else { exit::OK };
        return (code, format!("{v}\n").into_bytes());
    }
    let mut err = Vec::new();
    for e in &ev {
        let line = match e.sev {
            Sev::Error => cat!("check-drift: ERROR: ", e.msg, "\n"),
            Sev::Warning => cat!("check-drift: WARN: ", e.msg, "\n"),
            Sev::Note => cat!(e.msg, "\n"),
        };
        let _ = err.write_all(&line);
    }
    if errors > 0 {
        let _ = writeln!(
            err,
            "check-drift: FAIL — {errors} error(s), {warnings} warning(s)."
        );
        cx.diagnostic_bytes(&err);
        return (exit::FINDINGS, Vec::new());
    }
    cx.diagnostic_bytes(&err);
    (
        exit::OK,
        format!("check-drift: OK — 0 errors, {warnings} warning(s).\n").into_bytes(),
    )
}

#[cfg(test)]
mod tests {
    use super::marker_root;

    #[test]
    #[expect(clippy::unwrap_used, reason = "test scratch tree")]
    fn marker_root_accepts_a_docs_spec_only_project() {
        let base = vibe_core::testscratch::scratch("vibe-drift-marker", "docs-spec");
        let nested = base.join("a/b");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::create_dir_all(base.join("docs/spec")).unwrap();
        let got = marker_root(&nested);
        assert_eq!(got, &*base);
    }
}

/// The `code:` or `applies:` entry of a note that matches no tracked file.
pub(crate) struct Dead {
    /// Root-relative note path.
    pub note: String,
    pub key: &'static str,
    pub entry: String,
}

/// The dead entries of `notes` (root-relative path and bytes), for drift and
/// tidy. A warning only, so archive, quick, templates and features (their code
/// may be unbuilt) are left out. `None`: there are entries to check, but no
/// project or no Git to check them against.
pub(crate) fn dead_entries<'a>(
    cx: &crate::api::Execution<'_>,
    project: Option<&Path>,
    notes: impl IntoIterator<Item = (&'a str, &'a [u8])>,
) -> Option<Vec<Dead>> {
    let mut all = Vec::new();
    for (note, text) in notes {
        let parts: Vec<&str> = note.split('/').collect();
        if parts.iter().any(|p| p.starts_with('.'))
            || matches!(place(&parts), Place::Exempt | Place::Feature)
        {
            continue;
        }
        let Some(fm) = frontmatter::parse(text) else {
            continue;
        };
        for key in ["code", "applies"] {
            all.extend(fm.paths(key).into_iter().map(|entry| Dead {
                note: note.to_string(),
                key,
                entry,
            }));
        }
    }
    if all.is_empty() {
        return Some(all);
    }
    let out = crate::git::git(cx, project?, &["ls-files", "-z"])?;
    let tracked: Vec<String> = out
        .split(|&b| b == 0)
        .filter(|p| !p.is_empty())
        .map(lossy)
        .collect();
    all.retain(|d| !tracked.iter().any(|path| covers(&d.entry, path).is_some()));
    Some(all)
}

pub(crate) fn dead_skipped() -> Value {
    json!({"code":"dead_paths_skipped","message":"Dead path check skipped: tracked files are not available"})
}

/// The findings, and whether the dead path check was skipped.
fn produce(
    cx: &crate::api::Execution<'_>,
    dir: &Path,
    project: Option<&Path>,
    artifacts: &Path,
    (d, artifact_display): (&str, &str),
    pre_merge: bool,
    managed: bool,
) -> (Vec<Event>, bool) {
    let mut ev: Vec<Event> = Vec::new();
    let features = crate::adherence::feature_dirs(dir, managed);

    // (b) NOT STARTED units left in a live feature plan.
    for dir in &features {
        let path = dir.join("plan.md");
        if !path.is_file() {
            continue;
        }
        let rel = format!("{d}/features/{}/plan.md", name_of(dir));
        let Some(text) = read_closed(&path, &rel, &mut ev) else {
            continue;
        };
        for (i, line) in lines(&text).into_iter().enumerate() {
            if find(line, b"NOT STARTED").is_some() {
                ev.push(event(
                    Sev::Warning,
                    "unstarted_unit",
                    cat!(
                        "NOT STARTED unit in ",
                        rel,
                        ":",
                        (i + 1).to_string(),
                        ":",
                        line
                    ),
                    Some(rel.clone()),
                ));
            }
        }
    }

    // (c) hand-written test counts in README.md or the tree (archive excluded).
    let mut targets: Vec<(String, PathBuf)> = Vec::new();
    if let Some(project) = project
        && project.join("README.md").is_file()
    {
        targets.push(("README.md".into(), project.join("README.md")));
    }
    let (rels, walk_errs) = count_targets(dir, d);
    for (shown, e) in &walk_errs {
        ev.push(unreadable(shown, e));
    }
    for rel in &rels {
        let path = dir.join(rel);
        targets.push((format!("{d}/{rel}"), path));
    }
    for (shown, path) in &targets {
        let Some(text) = read_closed(path, shown, &mut ev) else {
            continue;
        };
        for (i, line) in lines(&text).into_iter().enumerate() {
            if hand_count(line) {
                ev.push(event(
                    Sev::Error,
                    "test_count",
                    cat!(
                        "hand-written test count in ",
                        shown,
                        ":",
                        (i + 1).to_string(),
                        ":",
                        line
                    ),
                    Some(shown.clone()),
                ));
            }
        }
    }

    // Dead `code:` and `applies:` entries. Never an error; an unreadable note
    // is already a finding of the count walk above.
    let notes: Vec<(&str, Vec<u8>)> = rels
        .iter()
        .filter_map(|rel| Some((rel.as_str(), std::fs::read(dir.join(rel)).ok()?)))
        .collect();
    let dead = dead_entries(
        cx,
        project,
        notes.iter().map(|(rel, text)| (*rel, text.as_slice())),
    );
    let skipped = dead.is_none();
    for Dead { note, key, entry } in dead.unwrap_or_default() {
        let shown = format!("{d}/{note}");
        ev.push(event(
            Sev::Warning,
            "dead_path",
            cat!(
                "dead path in ",
                shown,
                ": ",
                key,
                " '",
                entry,
                "' matches no tracked file"
            ),
            Some(shown),
        ));
    }
    if skipped {
        ev.push(event(
            Sev::Note,
            "dead_paths_skipped",
            cat!("check-drift: note: dead path check skipped — tracked files are not available"),
            None,
        ));
    }

    let sev = if pre_merge { Sev::Error } else { Sev::Warning };

    // D56: a spec tension note is branch-local and must not reach a merge.
    // A missing questions/ dir is clean; an unreadable one fails closed.
    let questions = dir.join("questions");
    match std::fs::read_dir(&questions) {
        Ok(entries) => {
            let mut names: Vec<(String, bool)> = Vec::new();
            for entry in entries {
                match entry {
                    Ok(entry) => {
                        let name = entry.file_name().to_string_lossy().into_owned();
                        if !(name.starts_with("tension-") && name.ends_with(".md")) {
                            continue;
                        }
                        match std::fs::symlink_metadata(entry.path()) {
                            Ok(m) if m.file_type().is_symlink() => names.push((name, true)),
                            Ok(m) if m.is_file() => names.push((name, false)),
                            Ok(_) => {}
                            Err(e) => ev.push(event(
                                sev,
                                "unreadable_input",
                                cat!("cannot read ", d, "/questions: ", e.to_string()),
                                Some(format!("{d}/questions")),
                            )),
                        }
                    }
                    Err(e) => ev.push(event(
                        sev,
                        "unreadable_input",
                        cat!("cannot read ", d, "/questions: ", e.to_string()),
                        Some(format!("{d}/questions")),
                    )),
                }
            }
            names.sort();
            for (name, link) in names {
                let shown = format!("{d}/questions/{name}");
                let msg = if link {
                    cat!("spec tension note is a symlink: ", shown)
                } else {
                    cat!(
                        "spec tension note remains: ",
                        shown,
                        " — resolve it in strategy, or move it to the PR description or an issue, then delete it"
                    )
                };
                ev.push(event(sev, "tension", msg, Some(shown.clone())));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => ev.push(event(
            sev,
            "unreadable_input",
            cat!("cannot read ", d, "/questions: ", e.to_string()),
            Some(format!("{d}/questions")),
        )),
    }

    // D46 (P3c-R4): superpowers artifacts left in the tree. An unreadable
    // tree is a finding of the same severity (fail closed).
    match walk_all(artifacts) {
        Ok((files, links)) => {
            for rel in files {
                let shown = format!("{artifact_display}/{rel}");
                ev.push(event(
                    sev,
                    "artifact",
                    cat!(
                        "superpowers artifact remains: ",
                        shown,
                        " — promote its facts, then run vibe-spec promote <feature> --done"
                    ),
                    Some(shown.clone()),
                ));
            }
            // Never followed or deleted: still an artifact left behind.
            for rel in links {
                let shown = format!("{artifact_display}/{rel}");
                ev.push(event(
                    sev,
                    "artifact",
                    cat!("superpowers artifact is a symlink: ", shown),
                    Some(shown.clone()),
                ));
            }
        }
        Err(e) => ev.push(event(
            sev,
            "unreadable_input",
            cat!("cannot read docs/superpowers: ", e.to_string()),
            Some("docs/superpowers".to_string()),
        )),
    }

    (ev, skipped)
}
/// The combined CLI profile retains legacy drift severity and assigns source IDs.
pub(crate) fn pre_merge(
    cx: &crate::api::Execution<'_>,
    context: &crate::SpecContext,
    project: &Path,
) -> (Value, bool) {
    let (events, skipped) = produce(
        cx,
        &context.spec_root,
        Some(project),
        &context.artifact_root,
        ("spec", "superpowers"),
        true,
        true,
    );
    let incomplete = skipped || events.iter().any(|event| event.id == "unreadable_input");
    let errors = events
        .iter()
        .filter(|event| event.sev == Sev::Error)
        .count();
    let warnings = events
        .iter()
        .filter(|event| event.sev == Sev::Warning)
        .count();
    let findings: Vec<_> = events
        .iter()
        .filter(|event| event.sev != Sev::Note)
        .map(|event| {
            json!({
                "id": event.id,
                "severity": if event.sev == Sev::Error { "error" } else { "warning" },
                "message": lossy(&event.msg),
                "file": event.file,
            })
        })
        .collect();
    let diagnostics = if skipped {
        vec![dead_skipped()]
    } else {
        Vec::new()
    };
    (
        json!({"errors": errors, "warnings": warnings, "findings": findings, "diagnostics": diagnostics}),
        incomplete,
    )
}

#[derive(Clone, Debug)]
pub struct DriftRequest {
    pub selector: crate::ContextSelector,
    pub scope: crate::ValidationScope,
    pub pre_merge: bool,
}
pub(crate) fn data(
    cx: &crate::api::Execution<'_>,
    context: &crate::SpecContext,
    request: &DriftRequest,
) -> Result<Value, crate::SpecError> {
    let code = if request.scope == crate::ValidationScope::WithCode {
        Some(context.require_project()?)
    } else {
        None
    };
    let (events, skipped) = produce(
        cx,
        &context.spec_root,
        code.as_deref(),
        &context.artifact_root,
        ("spec", "superpowers"),
        request.pre_merge,
        true,
    );
    let mut diagnostics = Vec::new();
    if code.is_none() {
        diagnostics.push(
            json!({"code":"code_checks_skipped","message":"Code drift checks were not examined"}),
        );
    }
    if skipped {
        diagnostics.push(dead_skipped());
    }
    Ok(
        json!({"v":1,"root":"spec","pre_merge":request.pre_merge,"errors":events.iter().filter(|e|e.sev==Sev::Error).count(),"warnings":events.iter().filter(|e|e.sev==Sev::Warning).count(),"features":[],"findings":events.iter().filter(|e|e.sev!=Sev::Note).map(|e|json!({"severity":if e.sev==Sev::Error{"error"}else{"warning"},"message":lossy(&e.msg),"file":e.file})).collect::<Vec<_>>(),"diagnostics":diagnostics}),
    )
}

pub(crate) fn managed_cli(
    api: &crate::SpecApi,
    selector: &crate::ContextSelector,
    scope: crate::ValidationScope,
    pre_merge: bool,
    json_out: bool,
    cx: &crate::api::Execution<'_>,
) -> Result<(u8, Vec<u8>), crate::SpecError> {
    let (_, (events, skipped)) = crate::cli::read_contextual(api, selector, cx, |context| {
        crate::documents::collect(context)?;
        let project = if scope == crate::ValidationScope::WithCode {
            Some(context.require_project()?)
        } else {
            None
        };
        Ok(produce(
            cx,
            &context.spec_root,
            project.as_deref(),
            &context.artifact_root,
            ("spec", "superpowers"),
            pre_merge,
            true,
        ))
    })?;
    Ok(finish(
        cx,
        "spec",
        &Options {
            pre_merge,
            json: json_out,
        },
        events,
        skipped,
    ))
}
