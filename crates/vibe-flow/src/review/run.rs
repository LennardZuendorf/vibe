//! One review run, start to close: settings at the branch point, the candidate
//! snapshot, the host, the run store, the stages, the verifiers, the verdict.
//!
//! The run never touches the flow cursor or the source tree. It reads the
//! candidate, writes under the run store, and closes through
//! [`report::close`], which takes the verdict only from [`gate::derive`].
use super::brief;
use super::finding::{Finding, id_ok};
use super::gate::{self, Facts, Stage};
use super::host;
use super::report::{self, EvidenceTarget};
use super::settings::{self, Loaded, git};
use super::stage::{self, Raised, Shared, Worktree};
use super::store::{NewRun, RunState, Store};
use super::verify;
use crate::paths::{Env, FlowPaths};
use crate::{candidate, guided, runtime};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use vibe_core::dirs::Env as VibeEnv;

pub struct Context<'a> {
    pub paths: &'a FlowPaths,
    /// Environment lookups for host inference (`CLAUDECODE`).
    pub env: &'a dyn Env,
    /// The parent environment handed to the spawner, which scrubs it.
    pub vars: Vec<(String, String)>,
}

pub struct Options<'a> {
    pub host: Option<&'a str>,
    pub base: Option<&'a str>,
    /// Worktree roots to review; empty means the project root.
    pub worktrees: &'a [PathBuf],
    pub feature: Option<&'a str>,
    pub record: Option<&'a EvidenceTarget>,
    /// The caller passed `--continue`: the run does not count as automatic.
    pub explicit: bool,
}

#[derive(Debug)]
pub enum RunError {
    /// The caller asked for something the command cannot do: exit 2.
    Usage(String),
    /// The run cap stopped the request: exit 3.
    Stopped(String),
    /// The engine could not finish: exit 3.
    Failed(String),
}

impl RunError {
    pub fn message(&self) -> &str {
        match self {
            Self::Usage(m) | Self::Stopped(m) | Self::Failed(m) => m,
        }
    }
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message())
    }
}

impl std::error::Error for RunError {}

/// What a request ended with: a run it closed, or an existing run it returned.
#[derive(Debug)]
pub struct Executed {
    pub run_id: String,
    /// The request returned a run for an unchanged candidate; no agent started.
    pub existing: bool,
    /// `done`, or `running` when an existing run is still open after the wait.
    pub state: String,
    pub verdict: Option<gate::Verdict>,
    pub reason: Option<String>,
    /// The report path relative to the project root.
    pub report: Option<String>,
    /// `latest.json` for a closed run, the status document for an open one.
    pub result: Value,
    pub exit: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct GuidedCandidate {
    pub head: String,
    tree: String,
    pub digest: String,
    base: String,
    pub(super) merge_base: String,
    index: String,
    files: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Artifact {
    path: String,
    revision: String,
    digest: String,
}

impl Artifact {
    fn parse(doc: &Value) -> Result<Self, String> {
        Ok(Self {
            path: field(doc, "path")?.into(),
            revision: field(doc, "revision")?.into(),
            digest: field(doc, "digest")?.into(),
        })
    }

    fn json(&self) -> Value {
        json!({"path": self.path, "revision": self.revision, "digest": self.digest})
    }
}

impl GuidedCandidate {
    fn parse(doc: &Value) -> Result<Self, String> {
        Ok(Self {
            head: field(doc, "head")?.into(),
            tree: field(doc, "tree")?.into(),
            digest: field(doc, "digest")?.into(),
            base: field(doc, "base")?.into(),
            merge_base: field(doc, "merge_base")?.into(),
            index: field(doc, "index")?.into(),
            files: serde_json::from_value(doc["files"].clone()).map_err(|e| e.to_string())?,
        })
    }

    fn json(&self) -> Value {
        json!({
            "head": self.head, "tree": self.tree, "digest": self.digest,
            "base": self.base, "merge_base": self.merge_base, "index": self.index,
            "files": self.files,
        })
    }
}

/// The identity shared by capture, reuse, publication and read-only Task status.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct GuidedIdentity {
    v: u8,
    task_id: String,
    reservation_id: String,
    pub(super) flow_run: String,
    flow_revision: u64,
    verify_epoch: u64,
    approval_id: String,
    cursor: String,
    selection: Value,
    pub(super) feature: String,
    pub(super) host: String,
    spec_revision: String,
    requirements: String,
    plan: Artifact,
    design: Artifact,
    pub candidate: GuidedCandidate,
}

fn field<'a>(doc: &'a Value, key: &str) -> Result<&'a str, String> {
    doc[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("guided review has no {key}"))
}

impl GuidedIdentity {
    pub(crate) fn json(&self) -> Value {
        json!({
            "v": self.v, "task_id": self.task_id, "reservation_id": self.reservation_id,
            "flow_run": self.flow_run, "flow_revision": self.flow_revision,
            "verify_epoch": self.verify_epoch, "approval_id": self.approval_id,
            "cursor": self.cursor, "selection": self.selection, "feature": self.feature,
            "host": self.host, "spec_revision": self.spec_revision, "requirements": self.requirements,
            "plan": self.plan.json(), "design": self.design.json(), "candidate": self.candidate.json(),
        })
    }

    fn parse(doc: &Value) -> Result<Self, String> {
        let binding = Self {
            v: 1,
            task_id: field(doc, "task_id")?.into(),
            reservation_id: field(doc, "reservation_id")?.into(),
            flow_run: field(doc, "flow_run")?.into(),
            flow_revision: doc["flow_revision"]
                .as_u64()
                .ok_or("missing guided review revision")?,
            verify_epoch: doc["verify_epoch"]
                .as_u64()
                .ok_or("missing guided review epoch")?,
            approval_id: field(doc, "approval_id")?.into(),
            cursor: field(doc, "cursor")?.into(),
            selection: doc["selection"].clone(),
            feature: field(doc, "feature")?.into(),
            host: field(doc, "host")?.into(),
            spec_revision: field(doc, "spec_revision")?.into(),
            requirements: field(doc, "requirements")?.into(),
            plan: Artifact::parse(&doc["plan"])?,
            design: Artifact::parse(&doc["design"])?,
            candidate: GuidedCandidate::parse(&doc["candidate"])?,
        };
        if binding.json() != *doc {
            return Err("unrecognized guided review binding".into());
        }
        Ok(binding)
    }

    fn capture(
        paths: &FlowPaths,
        state: &guided::GuidedState,
        preview: &Value,
        host: &str,
    ) -> Result<Self, String> {
        if state.state != "feature.verify" {
            return Err("guided review requires the pinned run in feature.verify".into());
        }
        let projection = state.project_preview(paths, Some(preview));
        if projection["approval_current"] != true {
            return Err(projection["approval_problem"]
                .as_str()
                .unwrap_or("guided review requires a current plan approval")
                .into());
        }
        if !candidate::guided_clean(paths.root())? {
            return Err("guided review requires a clean checkout".into());
        }
        let observed = guided::candidate_state(paths, state)?;
        if projection["verify_candidate"] != observed {
            return Err("guided candidate changed since entering feature.verify".into());
        }
        if guided::active(paths)?.is_none_or(|current| {
            current.run_id != state.run_id
                || current.revision != state.revision
                || current.cursor_fingerprint != state.cursor_fingerprint
        }) {
            return Err("guided Flow run changed during review capture".into());
        }
        Ok(Self {
            v: 1,
            task_id: state.task_id.clone(),
            reservation_id: state.reservation_id.clone(),
            flow_run: state.run_id.clone(),
            flow_revision: state.revision,
            verify_epoch: projection["verify_epoch"]
                .as_u64()
                .filter(|n| *n > 0)
                .ok_or("guided review has no verify epoch")?,
            approval_id: field(&projection, "approval_id")?.into(),
            cursor: state.cursor_fingerprint.clone(),
            selection: state.context().clone(),
            feature: field(state.context(), "feature")?.into(),
            host: host.into(),
            spec_revision: field(preview, "revision")?.into(),
            requirements: field(&preview["requirements"], "digest")?.into(),
            plan: Artifact::parse(&preview["plan"])?,
            design: Artifact::parse(&preview["design"])?,
            candidate: GuidedCandidate::parse(&observed)?,
        })
    }

    fn check(&self, paths: &FlowPaths, base: Option<&str>) -> Result<(), String> {
        let state = guided::active(paths)?.ok_or("guided review Flow binding was released")?;
        let preview = guided::live_spec(state.context())?;
        let live = Self::capture(paths, &state, &preview, &self.host)?;
        if live != *self {
            return Err("guided review inputs changed while waiting for the result".into());
        }
        live.check_base(paths, base)
    }

    fn check_base(&self, paths: &FlowPaths, supplied: Option<&str>) -> Result<(), String> {
        if let Some(base) = supplied {
            let commit = guided::git(
                paths.root(),
                &[
                    "rev-parse",
                    "--verify",
                    "--end-of-options",
                    &format!("{base}^{{commit}}"),
                ],
            )?;
            if commit != self.candidate.base {
                return Err("review base does not match the selected base tip".into());
            }
        }
        Ok(())
    }
}

/// A fetch can wait while Flow revokes or replaces the approval. Revalidate before returning.
pub(crate) fn check_fetch(paths: &FlowPaths, id: &str, status: &Value) -> Result<(), String> {
    let store = Store::new(paths);
    if let Some(identity) = store
        .guided_record(id)?
        .or_else(|| status.get("guided").cloned())
    {
        let binding = GuidedIdentity::parse(&identity)?;
        let _held = runtime::locked(paths)?;
        binding.check(paths, None)?;
        store.require_latest(id, &binding)?;
        if status["guided"] != identity || status["run_id"] != id {
            return Err("saved guided review binding changed".into());
        }
        if status["state"] == "done" {
            report::verify_bound_result(paths, &store.run_path(id)?, id, status, &binding)?;
        }
    }
    Ok(())
}

/// Project a previously recorded review against local checkout and Spec observations.
/// Stored verdicts alone grant no authority.
pub fn recorded_review(
    paths: &FlowPaths,
    flow: &Value,
    preview: Option<&Value>,
) -> Result<Option<Value>, String> {
    let feature = field(&flow["context"], "feature")?;
    let Some(receipt) = report::read_receipt(paths, feature)? else {
        return Ok(None);
    };
    let store = Store::new(paths);
    let status = store.raw_status(&receipt.run)?;
    let Some(identity) = store
        .guided_record(&receipt.run)?
        .or_else(|| status.get("guided").cloned())
    else {
        return Ok(None);
    };
    let identity = GuidedIdentity::parse(&identity)?;
    if identity.task_id != flow["task_id"].as_str().unwrap_or_default()
        || identity.reservation_id != flow["reservation_id"].as_str().unwrap_or_default()
        || identity.feature != feature
    {
        return Ok(None);
    }
    let fresh = (|| {
        let state = guided::active(paths)?.ok_or("guided review Flow binding was released")?;
        let preview = preview.ok_or("current scoped Spec preview unavailable")?;
        let live = GuidedIdentity::capture(paths, &state, preview, &identity.host)?;
        if identity != live
            || flow["run_id"] != live.flow_run
            || flow["revision"] != live.flow_revision
        {
            return Err("recorded review does not match the live guided inputs".into());
        }
        report::verify_receipt(
            paths,
            &store.run_path(&receipt.run)?,
            &receipt,
            &status,
            &identity,
        )?;
        store.require_latest(&receipt.run, &identity)
    })();
    Ok(Some(json!({
        "run_id": receipt.run, "verdict": receipt.verdict,
        "head": identity.candidate.head, "tree": identity.candidate.tree,
        "base": identity.candidate.base, "merge_base": identity.candidate.merge_base,
        "host": identity.host, "fresh": fresh.is_ok(), "problem": fresh.err(),
    })))
}

fn failed<T>(e: impl std::fmt::Display) -> Result<T, RunError> {
    Err(RunError::Failed(e.to_string()))
}

fn candidate_of(roots: &[PathBuf]) -> Result<String, String> {
    let first = roots.first().ok_or("no worktree to review")?;
    if roots.len() == 1 {
        return candidate::snapshot(first);
    }
    let mut bytes = Vec::new();
    for r in roots {
        let snap = candidate::snapshot(r)?;
        bytes.extend_from_slice(&(snap.len() as u64).to_be_bytes());
        bytes.extend_from_slice(snap.as_bytes());
    }
    candidate::digest(first, &bytes)
}

fn default_base(root: &Path) -> Option<String> {
    ["origin/main", "main", "origin/master", "master"]
        .into_iter()
        .find(|c| {
            git(
                root,
                &[
                    "rev-parse",
                    "--verify",
                    "--quiet",
                    &format!("{c}^{{commit}}"),
                ],
            )
            .is_ok()
        })
        .map(str::to_string)
}

fn load_settings(venv: &VibeEnv, root: &Path, base: &str) -> Result<Loaded, RunError> {
    settings::load(venv, root, base).map_err(|e| {
        if e.starts_with("no branch point") || e.contains("not a usable base") {
            RunError::Usage(e)
        } else {
            RunError::Failed(e)
        }
    })
}

fn prepare(
    roots: &[PathBuf],
    base: &str,
    loaded: &Loaded,
    binding: Option<&GuidedIdentity>,
) -> Result<Vec<Worktree>, RunError> {
    let labels = stage::labels(roots);
    let mut out = Vec::new();
    for (i, root) in roots.iter().enumerate() {
        let bp = if i == 0 {
            loaded.branch_point.clone()
        } else {
            settings::branch_point(root, base).map_err(RunError::Usage)?
        };
        let changed = if let Some(binding) = binding {
            binding.candidate.files.keys().cloned().collect()
        } else {
            let mut changed = brief::changed_files(root, &bp).map_err(RunError::Failed)?;
            changed.retain(|p| !brief::engine_output(p));
            changed
        };
        let instructions = brief::collect_instructions(root, &bp, &changed, &loaded.settings)
            .map_err(RunError::Failed)?;
        let sensitive = brief::sensitive_changes(&changed, &loaded.settings);
        let prefix = if roots.len() > 1 {
            format!("{}/", labels[i])
        } else {
            String::new()
        };
        let diff = if let Some(binding) = binding {
            let head = &binding.candidate.head;
            let text = guided::git(
                root,
                &[
                    "diff",
                    "--no-color",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--src-prefix=a/",
                    "--dst-prefix=b/",
                    &bp,
                    head,
                    "--",
                ],
            )
            .map_err(RunError::Failed)?;
            let total_lines = text.lines().count();
            let cap = brief::DIFF_LINE_CAP;
            brief::ChangeDiff {
                text: text
                    .lines()
                    .take(cap)
                    .map(|line| format!("{line}\n"))
                    .collect(),
                total_lines,
                cut: total_lines > cap,
            }
        } else {
            brief::change_diff(root, &bp, &prefix).map_err(RunError::Failed)?
        };
        let plain_diff = if prefix.is_empty() {
            diff.clone()
        } else {
            brief::change_diff(root, &bp, "").map_err(RunError::Failed)?
        };
        out.push(Worktree {
            root: root.clone(),
            label: labels[i].clone(),
            commits: stage::commit_messages(root, &bp),
            branch_point: bp,
            changed,
            instructions,
            sensitive,
            diff,
            plain_diff,
        });
    }
    Ok(out)
}

fn existing(
    cx: &Context,
    store: &Store,
    id: &str,
    record: Option<&EvidenceTarget>,
    binding: Option<&GuidedIdentity>,
    base: Option<&str>,
) -> Result<Executed, RunError> {
    let st = match store.fetch(id, Duration::from_secs(120)) {
        Ok(st) => st,
        Err(e) => return failed(e),
    };
    let _held = if let Some(binding) = binding {
        let held = runtime::locked(cx.paths).map_err(RunError::Failed)?;
        binding.check(cx.paths, base).map_err(RunError::Failed)?;
        store
            .require_latest(id, binding)
            .map_err(RunError::Failed)?;
        let identity = binding.json();
        if st["guided"] != identity {
            return failed("saved guided review binding changed");
        }
        Some(held)
    } else {
        if store.is_guided(id, &st).map_err(RunError::Failed)? {
            return failed("standalone review cannot reuse a guided review");
        }
        None
    };
    let dir = cx.paths.reviews_dir().join(id);
    if st["state"] != "done" {
        return Ok(Executed {
            run_id: id.to_string(),
            existing: true,
            state: st["state"].as_str().unwrap_or("running").to_string(),
            verdict: None,
            reason: st["reason"].as_str().map(str::to_string),
            report: None,
            result: st,
            exit: crate::review::EXIT_INCOMPLETE,
        });
    }
    let result = if let Some(binding) = binding {
        report::verify_bound_result(cx.paths, &dir, id, &st, binding).map_err(RunError::Failed)?
    } else {
        let path = dir.join("latest.json");
        let text = std::fs::read_to_string(&path)
            .map_err(|e| RunError::Failed(format!("{}: {e}", path.display())))?;
        serde_json::from_str(&text)
            .map_err(|e| RunError::Failed(format!("{}: {e}", path.display())))?
    };
    if let Some(target) = record {
        report::record_existing(cx.paths, &dir, target).map_err(RunError::Failed)?;
    }
    let verdict = result["verdict"].as_str().and_then(gate::Verdict::parse);
    let Some(v) = verdict else {
        return failed(format!("{id}: latest.json has no verdict"));
    };
    Ok(Executed {
        run_id: id.to_string(),
        existing: true,
        state: "done".into(),
        verdict: Some(v),
        reason: result["reason"].as_str().map(str::to_string),
        report: st["report"].as_str().map(str::to_string),
        result,
        exit: gate::exit_status(v),
    })
}

fn raised_findings(raised: &[Raised]) -> Vec<Finding> {
    raised.iter().map(|r| r.finding.clone()).collect()
}

/// Run one review. `on_run` is called once the run exists (or the existing run
/// for an unchanged candidate is found), before any agent starts.
pub fn execute(
    cx: &Context,
    opts: &Options,
    on_run: &dyn Fn(&str, bool),
) -> Result<Executed, RunError> {
    if let Some(f) = opts.feature
        && (!id_ok(f) || f.starts_with('-'))
    {
        return Err(RunError::Usage(format!(
            "{f:?} is not a usable feature name"
        )));
    }
    let roots: Vec<PathBuf> = if opts.worktrees.is_empty() {
        vec![cx.paths.root().to_path_buf()]
    } else {
        opts.worktrees.to_vec()
    };
    for r in &roots {
        if !r.is_dir() {
            return Err(RunError::Usage(format!(
                "worktree {} is not a directory",
                r.display()
            )));
        }
    }
    let profile = host::resolve(opts.host, cx.env).map_err(|e| RunError::Usage(e.to_string()))?;
    let guided = guided::active(cx.paths).map_err(RunError::Failed)?;
    let (binding, scoped) = if let Some(state) = guided.as_ref() {
        let feature = field(state.context(), "feature").map_err(RunError::Failed)?;
        if roots.len() != 1
            || std::fs::canonicalize(&roots[0]).ok() != std::fs::canonicalize(cx.paths.root()).ok()
            || opts.feature.is_some_and(|f| f != feature)
            || opts
                .record
                .is_some_and(|r| !matches!(r, EvidenceTarget::Feature(f) if f == feature))
        {
            return Err(RunError::Usage(
                "guided review requires the pinned worktree and feature".into(),
            ));
        }
        let preview = guided::live_spec(state.context()).map_err(RunError::Failed)?;
        let binding = GuidedIdentity::capture(cx.paths, state, &preview, profile.id)
            .map_err(RunError::Failed)?;
        binding
            .check_base(cx.paths, opts.base)
            .map_err(RunError::Usage)?;
        let req = stage::scoped_requirements(&preview).map_err(RunError::Failed)?;
        (Some(binding), Some(req))
    } else {
        (None, None)
    };
    let feature = binding
        .as_ref()
        .map(|b| b.feature.as_str())
        .or(opts.feature);
    let base = match binding.as_ref() {
        Some(binding) => binding.candidate.base.clone(),
        None => opts.base.map(str::to_string).or_else(|| default_base(&roots[0])).ok_or_else(|| {
            RunError::Usage(
                "no base ref found (tried origin/main, main, origin/master, master); pass --base".into(),
            )
        })?,
    };
    let venv = VibeEnv::new(cx.vars.clone(), false);
    let loaded = load_settings(&venv, &roots[0], &base)?;
    let candidate = if let Some(binding) = &binding {
        if loaded.branch_point != binding.candidate.merge_base {
            return failed("guided review merge base changed during capture");
        }
        binding.candidate.digest.clone()
    } else {
        candidate_of(&roots).map_err(RunError::Failed)?
    };
    let store = Store::new(cx.paths);
    let admission = if let Some(binding) = &binding {
        let held = runtime::locked(cx.paths).map_err(RunError::Failed)?;
        binding
            .check(cx.paths, opts.base)
            .map_err(RunError::Failed)?;
        Some(held)
    } else {
        None
    };
    if !opts.explicit {
        let previous = match &binding {
            Some(binding) => store.existing_bound(binding),
            None => store.existing_run(&candidate, &loaded.branch_point, profile.id, feature),
        };
        if let Some(id) = previous.map_err(RunError::Failed)? {
            drop(admission);
            on_run(&id, true);
            return existing(cx, &store, &id, opts.record, binding.as_ref(), opts.base);
        }
    }
    if let Some(feature) = feature {
        store
            .check_bound_cap(
                feature,
                loaded.settings.limits.runs_per_feature,
                opts.explicit,
                binding.as_ref(),
            )
            .map_err(RunError::Stopped)?;
    }
    let prepared = if binding.is_none() {
        Some(prepare(&roots, &base, &loaded, None)?)
    } else {
        None
    };
    let prior = match feature.filter(|_| binding.is_none()) {
        Some(f) => store.prior(f, &candidate).map_err(RunError::Failed)?,
        None => Vec::new(),
    };
    let dismissed = match feature.filter(|_| binding.is_none()) {
        Some(f) => store.dismissed(f).map_err(RunError::Failed)?,
        None => Vec::new(),
    };
    let handle = store
        .create_bound(
            &NewRun {
                candidate: &candidate,
                base: &loaded.branch_point,
                host: profile.id,
                feature,
                explicit: opts.explicit,
            },
            binding.as_ref(),
            &|_| {},
        )
        .map_err(RunError::Failed)?;
    drop(admission);
    on_run(handle.id(), false);

    let outcome = (|| -> Result<Executed, String> {
        let wts = match prepared {
            Some(wts) => wts,
            None => prepare(&roots, &base, &loaded, binding.as_ref()).map_err(|e| e.to_string())?,
        };
        let scratch_lock = Mutex::new(());
        let not_copied = Mutex::new(BTreeSet::new());
        let scratch_residue = Arc::new(Mutex::new(Vec::new()));
        let sh = Shared {
            profile,
            settings: &loaded.settings,
            vars: &cx.vars,
            venv: &venv,
            run_id: handle.id(),
            prior: &prior,
            dismissed: &dismissed,
            wts: &wts,
            scratch_lock: &scratch_lock,
            not_copied: &not_copied,
            guided: binding.as_ref(),
            scratch_residue: &scratch_residue,
        };
        let mut stages: Vec<Stage> = Vec::new();
        let mut raised: Vec<Raised> = Vec::new();
        let mut human: Vec<String> = Vec::new();
        let mut stage_hashes = BTreeMap::new();
        let mut record_stage = |r: &stage::StageResult| -> Result<(), String> {
            let name = r.stage.id.as_str();
            let artifact = format!("stages/{name}.json");
            if binding.is_some() {
                let hash = handle.write_hashed_immutable(&artifact, &r.report)?;
                stage_hashes.insert(name, hash);
            } else {
                handle.write_immutable(&artifact, &r.report)?;
            }
            stages.push(r.stage.clone());
            raised.extend(r.raised.iter().cloned());
            human.extend(r.human_checks.iter().cloned());
            handle.progress(&stages, &raised_findings(&raised))
        };
        match host::check_capabilities(profile) {
            Err(gap) => {
                for r in stage::all_could_not_run(&gap) {
                    record_stage(&r)?;
                }
            }
            Ok(()) => {
                let req = scoped.unwrap_or_else(|| {
                    stage::resolve_requirements(&wts[0].root, feature, &cx.vars)
                });
                stage::run_stages(&sh, &req, &mut record_stage)?;
            }
        }
        let verified = verify::verify_all(&sh, raised, &mut |live| {
            let _ = handle.progress(&stages, live);
        });
        for (id, why) in &verified.stage_failures {
            if let Some(s) = stages.iter_mut().find(|s| s.id == *id)
                && s.outcome == gate::Outcome::Ran
            {
                s.outcome = gate::Outcome::CouldNotRun(why.clone());
            }
        }
        let residue = scratch_residue.lock().unwrap_or_else(|e| e.into_inner());
        if !residue.is_empty() {
            return Err(residue.join("; "));
        }
        let live = if binding.is_some() {
            candidate.clone()
        } else {
            candidate_of(&roots)?
        };
        let derived = gate::derive(&Facts {
            reviewed: &candidate,
            live: &live,
            stages: &stages,
            findings: &verified.findings,
            blocking: &loaded.settings.blocking_tiers,
            allow_skip_without_requirements: binding.is_none()
                && loaded.settings.skip_without_requirements,
            human_checks: !human.is_empty(),
        });
        let ignored_copy: Vec<String> = not_copied
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .cloned()
            .collect();
        let mut nested: Vec<String> = Vec::new();
        for wt in &wts {
            for n in candidate::nested_repositories(&wt.root)? {
                nested.push(if wts.len() > 1 {
                    format!("{}/{n}", wt.label)
                } else {
                    n
                });
            }
        }
        nested.sort_unstable();
        let held = if let Some(binding) = &binding {
            let held = runtime::locked(cx.paths)?;
            binding.check(cx.paths, opts.base)?;
            store.require_latest(handle.id(), binding)?;
            Some(held)
        } else {
            if store.is_guided(handle.id(), &store.raw_status(handle.id())?)? {
                return Err("standalone review cannot close a guided review".into());
            }
            None
        };
        if let Some(held) = &held {
            held.verify()?;
        }
        let closed = report::close_bound(
            &handle,
            cx.paths,
            &report::Outcome {
                run_id: handle.id(),
                host: profile.id,
                candidate: &candidate,
                base: &loaded.branch_point,
                stages: &stages,
                findings: &verified.findings,
                rejected: &verified.rejected,
                settings_ignored: &loaded.ignored,
                ignored_files_not_copied: &ignored_copy,
                nested_repositories: &nested,
                derived: &derived,
            },
            opts.record,
            binding.as_ref().map(|binding| (binding, &stage_hashes)),
        )?;
        let text = std::fs::read_to_string(&closed.latest)
            .map_err(|e| format!("{}: {e}", closed.latest.display()))?;
        let result: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(Executed {
            run_id: handle.id().to_string(),
            existing: false,
            state: "done".into(),
            verdict: Some(derived.verdict),
            reason: derived.reason,
            report: Some(closed.report),
            result,
            exit: gate::exit_status(derived.verdict),
        })
    })();
    match outcome {
        Ok(done) => Ok(done),
        Err(e) => {
            let _ = handle.finish(RunState::Failed, None, Some(&e), None);
            Err(RunError::Failed(e))
        }
    }
}
