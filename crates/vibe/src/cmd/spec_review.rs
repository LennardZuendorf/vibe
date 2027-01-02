//! Unified adapter for the Spec Review profile. Spec supplies its read-only checks
//! and coverage results. Flow supplies its isolated reviewer and verifier.
use clap::Parser;
use serde_json::{Value, json};
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use vibe_flow::{paths::Process, review::spec};
use vibe_spec::{ContextSelector, Runtime, StorageMode};

#[derive(Parser)]
#[command(
    name = "vibe spec review",
    about = "Independently review an exact repo-first Spec candidate",
    long_about = "Independently review an exact repo-first Spec candidate. Supply request or approval evidence from outside the checkout only when the invoking operator or trusted workflow can attest that it is the user's original text. The CLI cannot authenticate authorship."
)]
struct Args {
    #[arg(long)]
    base: String,
    #[arg(long, conflicts_with = "check_run")]
    host: Option<String>,
    /// Operator-attested original user request from outside the checkout.
    #[arg(long, conflicts_with = "check_run")]
    request_file: Option<PathBuf>,
    /// Operator-attested proposal shown, affected rules and exact user approval.
    #[arg(long, conflicts_with = "check_run")]
    approval_file: Option<PathBuf>,
    /// Read a current private receipt without starting a reviewer.
    #[arg(long)]
    check_run: Option<String>,
    /// Require affirmative Strategy authorization on the review or receipt.
    #[arg(long)]
    strategy: bool,
    #[arg(long)]
    json: bool,
}

pub(super) fn local_scope(runtime: &Runtime, root: &Path) -> Result<spec::Scope, String> {
    let mode = vibe_spec::registered_identity(runtime, &ContextSelector::default())
        .map_err(|e| e.to_string())?;
    if mode == Some(StorageMode::GlobalFirst) {
        return Err("Spec Review requires Git-backed repo-first storage".into());
    }
    let cwd = runtime.cwd.canonicalize().map_err(|e| e.to_string())?;
    let invocation = relative_to(root, &cwd)?;
    let found = vibe_spec::discover_root(
        &cwd,
        None,
        runtime
            .env
            .get(&OsString::from("VIBE_SPEC_ROOT"))
            .map(OsString::as_os_str),
    )
    .map_err(|e| e.message())?;
    discovered_scope(root, invocation, found)
}

fn relative_to(root: &Path, physical: &Path) -> Result<PathBuf, String> {
    let relative = physical
        .strip_prefix(root)
        .map_err(|_| "Spec Review selection is outside the Git checkout")?;
    if relative.to_str().is_none() {
        return Err("Spec Review selection is not UTF-8".into());
    }
    Ok(relative.to_owned())
}

fn discovered_scope(
    root: &Path,
    invocation: PathBuf,
    found: vibe_spec::SpecRoot,
) -> Result<spec::Scope, String> {
    let path = relative_to(root, &found.dir.canonicalize().map_err(|e| e.to_string())?)?;
    let project = relative_to(
        root,
        &found.project.canonicalize().map_err(|e| e.to_string())?,
    )?;
    if path.as_os_str().is_empty()
        || !path.starts_with(&project)
        || !invocation.starts_with(&project)
    {
        return Err("Spec Review requires a spec root within its selected project and below the Git checkout".into());
    }
    Ok(spec::Scope {
        invocation,
        project,
        path,
        source: found.source.as_str().into(),
    })
}

fn output(runtime: &Runtime, args: &[&str], paths: &[String]) -> vibe_spec::CommandOutput {
    let argv: Vec<OsString> = [OsString::from("vibe-spec")]
        .into_iter()
        .chain(args.iter().map(OsString::from))
        .chain(paths.iter().map(OsString::from))
        .collect();
    vibe_spec::run_cli(&argv, runtime, &mut std::io::empty())
}

fn coverage(
    runtime: &Runtime,
    root: &Path,
    scope: &spec::Scope,
    changed: &[String],
) -> Result<String, String> {
    let paths = changed
        .iter()
        .filter_map(|path| Path::new(path).strip_prefix(&scope.project).ok())
        .filter_map(Path::to_str)
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if paths.is_empty() {
        return Ok("No changed paths.".into());
    }
    let found = output(runtime, &["for", "--json", "--"], &paths);
    if found.exit != 0 {
        return Err(format!(
            "spec coverage lookup failed: {}",
            String::from_utf8_lossy(&found.stderr)
        ));
    }
    let answer: Value = serde_json::from_slice(&found.stdout).map_err(|e| e.to_string())?;
    let notes = answer["notes"]
        .as_array()
        .ok_or("coverage lookup returned no note list")?;
    let mut rendered = String::new();
    for note in notes {
        let path = Path::new(
            note["path"]
                .as_str()
                .ok_or("coverage lookup returned a bad note path")?,
        );
        if path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
        {
            return Err("coverage lookup returned a path outside the snapshot".into());
        }
        let absolute = runtime
            .cwd
            .join(path)
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if !absolute.starts_with(root.join(&scope.path)) {
            return Err("a coverage note is outside the snapshot".into());
        }
        use std::io::Read as _;
        let mut contents = String::new();
        std::fs::File::open(absolute)
            .map_err(|e| e.to_string())?
            .take(32769)
            .read_to_string(&mut contents)
            .map_err(|e| e.to_string())?;
        if contents.len() > 32768 || rendered.len() + contents.len() > 65536 {
            return Err("the spec coverage exceeds the review's complete scope".into());
        }
        rendered.push_str(&format!(
            "\n{}\n{contents}\n",
            scope.project.join(path).display()
        ));
    }
    Ok(rendered)
}

fn validate(runtime: &Runtime) -> Result<Value, String> {
    let checked = output(
        runtime,
        &["validate", "--strict", "--pre-merge", "--json"],
        &[],
    );
    serde_json::from_slice(&checked.stdout).map_err(|_| {
        format!(
            "deterministic validation did not produce evidence: {}",
            String::from_utf8_lossy(&checked.stderr)
        )
    })
}

fn artifact_path(finding: &Value) -> Option<PathBuf> {
    if finding["id"] != "artifact" || finding["severity"] != "error" {
        return None;
    }
    let path = Path::new(finding["file"].as_str()?);
    let rel = path.strip_prefix("superpowers").ok()?;
    let mut components = rel.components();
    let Component::Normal(kind) = components.next()? else {
        return None;
    };
    if (kind == "plans" || kind == "specs")
        && components.all(|c| matches!(c, Component::Normal(_)))
        && rel.extension().is_some_and(|ext| ext == "md")
    {
        Some(Path::new("docs/superpowers").join(rel))
    } else {
        None
    }
}

fn review_outcome(
    candidate: &Value,
    baseline: &Value,
    baseline_root: &Path,
    candidate_root: &Path,
    shared_project: Option<&Path>,
) -> (&'static str, Vec<Value>) {
    if candidate["outcome"] == "passed" {
        return ("passed", Vec::new());
    }
    if candidate["outcome"] != "failed" {
        return ("incomplete", Vec::new());
    }
    let inherited: Vec<_> = candidate["drift"]["findings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|finding| {
            matches!(baseline["outcome"].as_str(), Some("passed" | "failed"))
                && baseline["drift"]["findings"]
                    .as_array()
                    .is_some_and(|old| old.contains(finding))
                && shared_project.is_some_and(|project| {
                    artifact_path(finding).is_some_and(|path| {
                        spec::unchanged_artifact(baseline_root, candidate_root, &project.join(path))
                    })
                })
        })
        .map(|finding| finding["file"].clone())
        .collect();
    let only_inherited = candidate["validate"]["errors"].as_u64() == Some(0)
        && candidate["drift"]["errors"].as_u64() == Some(inherited.len() as u64)
        && !inherited.is_empty();
    (if only_inherited { "passed" } else { "failed" }, inherited)
}

fn snapshot_scope(root: &Path, selection: &spec::Scope) -> Result<Option<spec::Scope>, String> {
    let cwd = root.join(&selection.invocation);
    let explicit = (selection.source == "env").then(|| root.join(&selection.path));
    match vibe_spec::discover_root(&cwd, None, explicit.as_deref().map(Path::as_os_str)) {
        Ok(found) => {
            let scope = discovered_scope(root, selection.invocation.clone(), found)?;
            if explicit.is_some() && scope.path != selection.path {
                return Err(
                    "the explicit spec override resolves to a different snapshot path".into(),
                );
            }
            Ok(Some(scope))
        }
        Err(vibe_spec::RootMiss::NotFound) => Ok(None),
        Err(vibe_spec::RootMiss::Missing { path, .. })
            if explicit.as_ref() == Some(&path) && !path.exists() =>
        {
            Ok(None)
        }
        Err(error) => Err(format!(
            "cannot resolve the snapshot spec scope: {}",
            error.message()
        )),
    }
}

fn snapshot_runtime(
    original: &Runtime,
    private: &Path,
    root: &Path,
    scope: &spec::Scope,
) -> Runtime {
    // At the discovered project origin, default/config discovery agrees with
    // the invocation while relative code paths and returned notes use that origin.
    let mut isolated = Runtime {
        cwd: root.join(&scope.project),
        env: Default::default(),
    };
    if let Some(path) = original.env.get(&OsString::from("PATH")) {
        isolated.env.insert("PATH".into(), path.clone());
    }
    isolated.env.insert("HOME".into(), private.into());
    isolated
        .env
        .insert("VIBE_STORE".into(), private.join("store").into());
    if scope.source == "env" {
        isolated
            .env
            .insert("VIBE_SPEC_ROOT".into(), root.join(&scope.path).into());
    }
    isolated
}

fn observe(runtime: &Runtime, inputs: &spec::Inputs<'_>) -> Result<spec::Observed, String> {
    let baseline = snapshot_scope(inputs.baseline, inputs.scope)?;
    let (baseline_coverage, baseline_check) = match &baseline {
        Some(scope) => {
            let view = snapshot_runtime(runtime, inputs.private, inputs.baseline, scope);
            (
                coverage(&view, inputs.baseline, scope, inputs.changed)?,
                validate(&view)?,
            )
        }
        None => (
            "No selected spec root at the branch point.".into(),
            Value::Null,
        ),
    };
    let scope = inputs.scope;
    if snapshot_scope(inputs.candidate, scope)?.as_ref() != Some(scope) {
        return Err("the working snapshot differs from the original Spec Review selection".into());
    }
    let shared_project = baseline
        .as_ref()
        .filter(|base| base.project == scope.project)
        .map(|base| base.project.as_path());
    let candidate = snapshot_runtime(runtime, inputs.private, inputs.candidate, scope);
    let mut candidate_coverage = coverage(&candidate, inputs.candidate, scope, inputs.changed)?;
    let mut deterministic = validate(&candidate)?;
    let working_absolute = deterministic["outcome"].clone();
    let (working, inherited) = review_outcome(
        &deterministic,
        &baseline_check,
        inputs.baseline,
        inputs.working_checkout,
        shared_project,
    );
    deterministic["working"] = json!({"absolute_outcome": working_absolute,
        "review_outcome": working, "inherited_artifacts": inherited});
    let mut staged = "passed";
    if let Some(root) = inputs.indexed {
        candidate_coverage.push_str("\n--- Git index spec coverage ---\n");
        if let Some(indexed) = snapshot_scope(root, scope)?
            .filter(|indexed| indexed.project == scope.project && indexed.path == scope.path)
        {
            let view = snapshot_runtime(runtime, inputs.private, root, &indexed);
            candidate_coverage.push_str(&coverage(&view, root, &indexed, inputs.changed)?);
            let mut checked = validate(&view)?;
            let (outcome, inherited) = review_outcome(
                &checked,
                &baseline_check,
                inputs.baseline,
                root,
                shared_project,
            );
            staged = outcome;
            checked["review_outcome"] = json!(staged);
            checked["inherited_artifacts"] = json!(inherited);
            deterministic["staged"] = checked;
        } else {
            candidate_coverage
                .push_str("The Git index does not preserve the working Spec Review selection.\n");
            deterministic["staged"] = json!({"outcome": "incomplete",
                "reason": "The Git index does not preserve the working Spec Review selection"});
            staged = "incomplete";
        }
    }
    deterministic["profile"] = json!("spec-review-deterministic");
    deterministic["outcome"] = json!(match (working, staged) {
        ("incomplete", _) | (_, "incomplete") => "incomplete",
        ("failed", _) | (_, "failed") => "failed",
        _ => "passed",
    });
    Ok(spec::Observed {
        baseline_coverage,
        candidate_coverage,
        deterministic,
    })
}

pub(super) fn run(argv: &[OsString]) -> u8 {
    let args = match Args::try_parse_from(argv) {
        Ok(args) => args,
        Err(error) => {
            let code = u8::from(error.use_stderr()) * 2;
            let _ = error.print();
            return code;
        }
    };
    let result = (|| {
        use vibe_flow::review::run::RunError;
        let runtime = Runtime::from_process().map_err(|e| RunError::Failed(e.to_string()))?;
        let root = spec::repository_root(&runtime.cwd)
            .map_err(|_| RunError::Usage("Spec Review requires a Git checkout".into()))?;
        let scope = local_scope(&runtime, &root).map_err(RunError::Failed)?;
        let vars = runtime
            .env
            .iter()
            .filter_map(|(k, v)| Some((k.to_str()?.to_owned(), v.to_str()?.to_owned())))
            .collect::<Vec<_>>();
        let request = args.request_file.as_ref().map(|p| runtime.cwd.join(p));
        let approval = args.approval_file.as_ref().map(|p| runtime.cwd.join(p));
        let opts = spec::Options {
            root: &root,
            scope: &scope,
            base: &args.base,
            host: args.host.as_deref(),
            request: request.as_deref(),
            approval: approval.as_deref(),
            check_run: args.check_run.as_deref(),
            strategy: Some(args.strategy),
        };
        spec::execute(&opts, &Process, &vars, &|inputs| observe(&runtime, inputs))
    })();
    match result {
        Ok(out) => {
            if args.json {
                println!("{}", out.document);
            } else {
                let doc = &out.document;
                println!(
                    "Spec Review {}: {}",
                    doc["run_id"].as_str().unwrap_or_default(),
                    doc["verdict"].as_str().unwrap_or("human_needed")
                );
                println!(
                    "candidate: {}",
                    doc["binding"]["candidate"].as_str().unwrap_or_default()
                );
                println!(
                    "base: {}",
                    doc["binding"]["base"].as_str().unwrap_or_default()
                );
                if let Some(reason) = doc["reason"].as_str() {
                    println!("{reason}");
                }
                for check in doc["human_checks"].as_array().into_iter().flatten() {
                    println!("human check: {check}");
                }
                for finding in doc["findings"].as_array().into_iter().flatten() {
                    println!("{}: {}", finding["severity"], finding["summary"]);
                }
                for view in ["working", "staged"] {
                    for finding in doc["deterministic"][view]["inherited_artifacts"]
                        .as_array()
                        .into_iter()
                        .flatten()
                    {
                        println!(
                            "Inherited {view} artifact: {}",
                            finding.as_str().unwrap_or_default()
                        );
                    }
                }
                if doc["deterministic"]["outcome"] == "failed" {
                    println!(
                        "Validate pre-merge reported blockers. Run with --json to read the deterministic findings."
                    );
                }
            }
            out.exit
        }
        Err(error) => {
            use vibe_flow::review::run::RunError;
            let code = if matches!(error, RunError::Usage(_)) {
                2
            } else {
                3
            };
            if args.json {
                println!(
                    "{}",
                    serde_json::json!({"v": 1, "verdict": "human_needed", "reason": error.to_string()})
                );
            } else {
                eprintln!("vibe spec review: {error}");
            }
            code
        }
    }
}
