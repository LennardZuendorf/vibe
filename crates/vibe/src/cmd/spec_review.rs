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

pub(super) fn local_scope(runtime: &Runtime, root: &Path) -> Result<PathBuf, String> {
    let mode = vibe_spec::registered_identity(runtime, &ContextSelector::default())
        .map_err(|e| e.to_string())?;
    if mode == Some(StorageMode::GlobalFirst) {
        return Err("Spec Review requires Git-backed repo-first storage".into());
    }
    let found = vibe_spec::discover_root(
        &runtime.cwd,
        None,
        runtime
            .env
            .get(&OsString::from("VIBE_SPEC_ROOT"))
            .map(OsString::as_os_str),
    )
    .map_err(|e| e.message())?;
    let path = found.dir.canonicalize().map_err(|e| e.to_string())?;
    let scope = path
        .strip_prefix(root)
        .map_err(|_| "spec root is outside the Git checkout")?;
    if scope.as_os_str().is_empty() {
        return Err("Spec Review requires a spec root below the Git checkout".into());
    }
    Ok(scope.to_owned())
}

fn output(
    runtime: &Runtime,
    scope: &Path,
    args: &[&str],
    paths: &[String],
) -> vibe_spec::CommandOutput {
    let argv: Vec<OsString> = [
        OsString::from("vibe-spec"),
        OsString::from("--root"),
        scope.into(),
    ]
    .into_iter()
    .chain(args.iter().map(OsString::from))
    .chain(paths.iter().map(OsString::from))
    .collect();
    vibe_spec::run_cli(&argv, runtime, &mut std::io::empty())
}

fn coverage(runtime: &Runtime, scope: &Path, changed: &[String]) -> Result<String, String> {
    if changed.is_empty() {
        return Ok("No changed paths.".into());
    }
    let found = output(runtime, scope, &["for", "--json", "--"], changed);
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
        if !absolute.starts_with(&runtime.cwd) {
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
        rendered.push_str(&format!("\n{}\n{contents}\n", path.display()));
    }
    Ok(rendered)
}

fn validate(runtime: &Runtime, scope: &Path) -> Result<Value, String> {
    let checked = output(
        runtime,
        scope,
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
                && artifact_path(finding).is_some_and(|path| {
                    spec::unchanged_artifact(baseline_root, candidate_root, &path)
                })
        })
        .map(|finding| finding["file"].clone())
        .collect();
    let only_inherited = candidate["validate"]["errors"].as_u64() == Some(0)
        && candidate["drift"]["errors"].as_u64() == Some(inherited.len() as u64)
        && !inherited.is_empty();
    (if only_inherited { "passed" } else { "failed" }, inherited)
}

fn observe(runtime: &Runtime, inputs: &spec::Inputs<'_>) -> Result<spec::Observed, String> {
    let scratch_runtime = |root: &Path| {
        let mut isolated = Runtime {
            cwd: root.to_owned(),
            env: Default::default(),
        };
        if let Some(path) = runtime.env.get(&OsString::from("PATH")) {
            isolated.env.insert("PATH".into(), path.clone());
        }
        isolated.env.insert("HOME".into(), inputs.private.into());
        isolated
            .env
            .insert("VIBE_STORE".into(), inputs.private.join("store").into());
        isolated
    };
    let baseline_coverage = match inputs.baseline_scope {
        Some(scope) => coverage(
            &scratch_runtime(inputs.baseline),
            Path::new(scope),
            inputs.changed,
        )?,
        None => "No spec root at the branch point.".into(),
    };
    let baseline_check = match inputs.baseline_scope {
        Some(scope) => validate(&scratch_runtime(inputs.baseline), Path::new(scope))?,
        None => Value::Null,
    };
    let candidate = scratch_runtime(inputs.candidate);
    let mut candidate_coverage = coverage(&candidate, inputs.scope, inputs.changed)?;
    let mut deterministic = validate(&candidate, inputs.scope)?;
    let working_absolute = deterministic["outcome"].clone();
    let (working, inherited) = review_outcome(
        &deterministic,
        &baseline_check,
        inputs.baseline,
        inputs.working_checkout,
    );
    deterministic["working"] = json!({"absolute_outcome": working_absolute,
        "review_outcome": working, "inherited_artifacts": inherited});
    let mut staged = "passed";
    if let Some(indexed) = inputs.indexed {
        let indexed = scratch_runtime(indexed);
        let scope = match vibe_spec::discover_root(&indexed.cwd, None, None) {
            Ok(found) => {
                let physical = found.dir.canonicalize().map_err(|e| e.to_string())?;
                let relative = physical
                    .strip_prefix(&indexed.cwd)
                    .map_err(|_| "the staged spec root is outside the snapshot")?;
                if relative.as_os_str().is_empty() {
                    return Err("the staged spec root must be below the snapshot".into());
                }
                Some(relative.to_owned())
            }
            Err(vibe_spec::RootMiss::NotFound) => None,
            Err(error) => {
                return Err(format!(
                    "cannot resolve the staged spec scope: {}",
                    error.message()
                ));
            }
        };
        candidate_coverage.push_str("\n--- Git index spec coverage ---\n");
        if let Some(scope) = scope {
            candidate_coverage.push_str(&coverage(&indexed, &scope, inputs.changed)?);
            let mut checked = validate(&indexed, &scope)?;
            let (outcome, inherited) =
                review_outcome(&checked, &baseline_check, inputs.baseline, &indexed.cwd);
            staged = outcome;
            checked["review_outcome"] = json!(staged);
            checked["inherited_artifacts"] = json!(inherited);
            deterministic["staged"] = checked;
        } else {
            candidate_coverage.push_str("No spec root in the Git index.\n");
            deterministic["staged"] =
                json!({"outcome": "incomplete", "reason": "No spec root in the Git index"});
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
