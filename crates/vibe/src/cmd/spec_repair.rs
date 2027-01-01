//! Unified adapter for the one-file, separately approved agent repair pilot.
use clap::Parser;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use vibe_flow::{candidate::digest, paths::Process, review::spec};
use vibe_spec::{AgentEdit, Runtime};

const PLAN_CAP: u64 = 256 * 1024;

#[derive(Parser)]
#[command(name = "vibe spec fix --agent")]
struct Propose {
    #[arg(long)]
    agent: bool,
    #[arg(long)]
    base: String,
    #[arg(long)]
    review: String,
    #[arg(long)]
    host: Option<String>,
    #[arg(long)]
    proposal_out: PathBuf,
    #[arg(long)]
    json: bool,
    #[arg(last = true, required = true)]
    path: PathBuf,
}

#[derive(Parser)]
#[command(name = "vibe spec fix --apply-plan")]
struct Apply {
    #[arg(long)]
    apply_plan: PathBuf,
    #[arg(long)]
    approve: String,
    #[arg(long)]
    json: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    v: u32,
    id: String,
    proposal: Proposal,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    binding: Value,
    review: String,
    target: String,
    edit: AgentEdit,
    findings: Value,
    reason: String,
    diff: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Suggestion {
    replacement: String,
    reason: String,
}

struct Session {
    runtime: Runtime,
    root: PathBuf,
    scope: spec::Scope,
    vars: Vec<(String, String)>,
}

impl Session {
    fn new() -> Result<Self, String> {
        let runtime = Runtime::from_process().map_err(|e| e.to_string())?;
        let root = spec::repository_root(&runtime.cwd)?;
        let scope = super::review::local_scope(&runtime, &root)?;
        let vars = runtime
            .env
            .iter()
            .filter_map(|(key, value)| Some((key.to_str()?.to_owned(), value.to_str()?.to_owned())))
            .collect();
        Ok(Self {
            runtime,
            root,
            scope,
            vars,
        })
    }

    fn review(&self, base: &str, id: &str, target: &str) -> Result<Value, String> {
        let opts = spec::Options {
            root: &self.root,
            scope: &self.scope,
            base,
            host: None,
            request: None,
            approval: None,
            check_run: Some(id),
            strategy: None,
        };
        let doc = spec::execute(&opts, &Process, &self.vars, &|_| {
            Err("repair may only read an existing review".into())
        })
        .map_err(|e| e.to_string())?
        .document;
        if doc["complete"] != true
            || !matches!(doc["verdict"].as_str(), Some("passed" | "gaps_found"))
            || !matches!(
                doc["deterministic"]["outcome"].as_str(),
                Some("passed" | "failed")
            )
            || doc["human_checks"]
                .as_array()
                .is_none_or(|checks| !checks.is_empty())
        {
            return Err(
                "agent repair requires a current, completed review with no unresolved human checks"
                    .into(),
            );
        }
        let findings = doc["findings"]
            .as_array()
            .ok_or("review findings are unavailable")?;
        if findings.is_empty()
            || findings.len() > 8
            || doc["findings"].to_string().len() > 8192
            || findings.iter().any(|finding| {
                finding["verdict"] != "confirmed"
                    || finding["category"] == "requirement"
                    || finding["acknowledged"] != false
                    || finding["evidence"].as_array().is_none_or(|evidence| {
                        evidence.is_empty() || evidence.iter().any(|e| e["file"] != target)
                    })
            })
        {
            return Err("agent repair requires bounded confirmed findings solely on the selected file, without requirement changes".into());
        }
        Ok(doc)
    }

    fn target(&self, input: &Path) -> Result<String, String> {
        let input = self.runtime.cwd.join(input);
        let physical = input.canonicalize().map_err(|e| e.to_string())?;
        let relative = physical
            .strip_prefix(&self.root)
            .map_err(|_| "repair target is outside the checkout")?;
        if !relative.starts_with(&self.scope.path)
            || input
                .components()
                .any(|part| matches!(part, Component::ParentDir))
            || input.components().collect::<PathBuf>() != physical
        {
            return Err("repair target must be an unlinked path inside the selected spec".into());
        }
        let target = relative.to_str().ok_or("repair path is not UTF-8")?;
        if target.chars().any(|c| c.is_control() || c == '\\') {
            return Err("repair requires an unambiguous Markdown path".into());
        }
        Ok(target.to_owned())
    }
}

fn external(session: &Session, input: &Path) -> Result<PathBuf, String> {
    let path = session.runtime.cwd.join(input);
    let parent = path
        .parent()
        .ok_or("expected a proposal parent directory")?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if parent.starts_with(&session.root) {
        return Err("use a proposal file outside the reviewed checkout".into());
    }
    let leaf = path.file_name().ok_or("expected a proposal filename")?;
    Ok(parent.join(leaf))
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > PLAN_CAP {
        return Err("expected a bounded regular proposal file".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|e| e.to_string())?
        .take(PLAN_CAP + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > PLAN_CAP {
        return Err("proposal exceeds the size limit".into());
    }
    Ok(bytes)
}

fn create(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|e| e.to_string())?;
    let result = file.write_all(bytes).and_then(|()| file.sync_all());
    if let Err(why) = result {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(why.to_string());
    }
    Ok(())
}

fn id_for(root: &Path, proposal: &Proposal) -> Result<String, String> {
    let bytes = serde_json::to_vec(proposal).map_err(|e| e.to_string())?;
    Ok(digest(root, &bytes)?.replace("git-object:", "spec-fix-"))
}

fn lines(findings: &Value) -> Vec<usize> {
    findings
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|finding| finding["evidence"].as_array().into_iter().flatten())
        .filter_map(|entry| usize::try_from(entry["line"].as_u64()?).ok())
        .collect()
}

fn propose(args: Propose) -> Result<Value, String> {
    let session = Session::new()?;
    let target = session.target(&args.path)?;
    let reviewed = session.review(&args.base, &args.review, &target)?;
    let path = session.root.join(&target);
    if let Some(reason) = super::check_policy(&session.root, &target)? {
        return Err(format!("agent repair cannot apply on a warning: {reason}"));
    }
    let before =
        vibe_spec::agent_repair_source(&session.runtime, &path).map_err(|e| e.to_string())?;
    let out = external(&session, &args.proposal_out)?;
    if fs::symlink_metadata(&out).is_ok() {
        return Err("proposal output must be a new file".into());
    }
    let opts = spec::Options {
        root: &session.root,
        scope: &session.scope,
        base: &args.base,
        host: args.host.as_deref(),
        request: None,
        approval: None,
        check_run: None,
        strategy: None,
    };
    let answer = spec::suggest_repair(&opts, &Process, &session.vars, &reviewed, &target, &before)?;
    let Suggestion {
        replacement,
        reason,
    } = serde_json::from_value(answer)
        .map_err(|_| "host did not propose a safe one-file repair")?;
    if reason.trim().is_empty() || reason.len() > 2048 {
        return Err("host change is outside the presentation-only repair pilot".into());
    }
    let evidence = lines(&reviewed["findings"]);
    let edit = vibe_spec::preview_agent_edit(&session.runtime, &path, &replacement, &evidence)
        .map_err(|e| e.to_string())?;
    if edit.before != before {
        return Err("the repair target changed during proposal".into());
    }
    let diff = spec::repair_diff(&session.root, &session.vars, &edit.before, &edit.after)?;
    if session.review(&args.base, &args.review, &target)? != reviewed
        || vibe_spec::preview_agent_edit(&session.runtime, &path, &replacement, &evidence)
            .map_err(|e| e.to_string())?
            != edit
    {
        return Err("candidate or selected file changed during proposal".into());
    }
    let proposal = Proposal {
        binding: reviewed["binding"].clone(),
        review: args.review,
        target,
        edit,
        findings: reviewed["findings"].clone(),
        reason,
        diff,
    };
    let id = id_for(&session.root, &proposal)?;
    let plan = Plan { v: 1, id, proposal };
    let bytes = serde_json::to_vec_pretty(&plan).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > PLAN_CAP {
        return Err("proposal exceeds the size limit".into());
    }
    let store = spec::repair_store(&session.root, &session.vars, true)?;
    let trusted = store.join(format!("{}.json", plan.id));
    if read(&trusted).ok().as_deref() != Some(&bytes) {
        create(&trusted, &bytes)?;
    }
    create(&out, &bytes)?;
    let mut result = serde_json::to_value(plan).map_err(|e| e.to_string())?;
    result["status"] = json!("proposed");
    result["proposal_out"] = json!(out);
    Ok(result)
}

fn apply(args: Apply) -> Result<Value, String> {
    let session = Session::new()?;
    let path = external(&session, &args.apply_plan)?;
    let bytes = read(&path)?;
    let plan: Plan = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let proposal = &plan.proposal;
    if plan.v != 1 || args.approve != plan.id || plan.id != id_for(&session.root, proposal)? {
        return Err("approval does not match the exact proposal".into());
    }
    let store = spec::repair_store(&session.root, &session.vars, false)?;
    let trusted = store.join(format!("{}.json", plan.id));
    let used = store.join(format!("{}.used", plan.id));
    let ensure_unused = || {
        if fs::symlink_metadata(&used).is_ok() {
            Err("proposal was already used; obtain a new review and proposal".to_owned())
        } else {
            Ok(())
        }
    };
    ensure_unused()?;
    let base = proposal.binding["base_ref"]
        .as_str()
        .ok_or("proposal has no base ref")?;
    let target = session.target(&session.root.join(&proposal.target))?;
    if target != proposal.target {
        return Err("proposal target changed".into());
    }
    let claim = || {
        if read(&trusted).ok().as_deref() != Some(&bytes) || read(&path)? != bytes {
            return Err("proposal differs from the private record or is unavailable".into());
        }
        ensure_unused()?;
        let reviewed = session.review(base, &proposal.review, &target)?;
        if reviewed["binding"] != proposal.binding || reviewed["findings"] != proposal.findings {
            return Err("the approved review evidence changed".into());
        }
        // Claim before the first write. A failure from here on still requires a
        // new proposal, so a crash after a write cannot allow a replay.
        create(&used, plan.id.as_bytes())
    };
    let validation = vibe_spec::apply_agent_edit(
        &session.runtime,
        &session.root.join(&target),
        &proposal.edit,
        &lines(&proposal.findings),
        claim,
        &super::check_policy,
    )
    .map_err(|e| e.to_string())?;
    Ok(
        json!({"v":1, "id":plan.id, "status":"applied", "target":target,
        "validation":validation, "review_required":true, "pending_review_findings": proposal.findings}),
    )
}

fn show(value: &Value, json: bool) -> u8 {
    if json {
        println!("{value}");
    } else if value["status"] == "proposed" {
        println!(
            "Repair proposal {} for {}; base {}, candidate {}",
            value["id"],
            value["proposal"]["target"],
            value["proposal"]["binding"]["base"],
            value["proposal"]["binding"]["candidate"]
        );
        println!(
            "{}",
            vibe_flow::review::brief::fence_verbatim(
                "Agent reason",
                value["proposal"]["reason"].as_str().unwrap_or_default()
            )
        );
        println!(
            "{}",
            vibe_flow::review::brief::fence_verbatim(
                "Exact diff",
                value["proposal"]["diff"].as_str().unwrap_or_default()
            )
        );
        println!("Proposal file: {}", value["proposal_out"]);
    } else if value["status"] == "applied" {
        println!(
            "Applied {}; run a new exact-candidate Spec Review. Validate: {}",
            value["target"], value["validation"]
        );
    } else {
        eprintln!("vibe spec fix: {}", value["reason"]);
    }
    u8::from(
        value["status"] == "refused"
            || value["validation"]["incomplete"] == true
            || value["validation"]["errors"].as_u64().unwrap_or_default() > 0,
    )
}

pub(super) fn run(argv: &[OsString], agent: bool) -> u8 {
    fn parsed<T: Parser>(argv: &[OsString]) -> Result<T, u8> {
        T::try_parse_from(argv).map_err(|e| {
            let code = u8::from(e.use_stderr()) * 2;
            let _ = e.print();
            code
        })
    }
    let (json, result) = if agent {
        match parsed::<Propose>(argv) {
            Ok(args) => (args.json, propose(args)),
            Err(code) => return code,
        }
    } else {
        match parsed::<Apply>(argv) {
            Ok(args) => (args.json, apply(args)),
            Err(code) => return code,
        }
    };
    show(
        &result.unwrap_or_else(|why| json!({"v":1, "status":"refused", "reason":why})),
        json,
    )
}
