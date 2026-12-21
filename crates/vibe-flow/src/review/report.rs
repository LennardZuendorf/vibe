//! The review result: `latest.json`, `report.md`, `verdict.json` and the
//! derived evidence file.
//!
//! The verdict enters this module only inside [`gate::Derived`], the value
//! `gate::derive` returns. Nothing here takes a verdict from a caller.
use super::finding::{Finding, FindingVerdict, Severity, StageId};
use super::gate::{Derived, Outcome as StageOutcome, Stage, Verdict};
use super::run::GuidedIdentity;
use super::store::{RunHandle, RunState};
use crate::paths::FlowPaths;
use crate::runtime::confined;
use serde_json::{Map, Value, json};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use vibe_core::{fs::write_atomic, markers::hash_bytes};

/// Everything a closed run reports. The verdict is [`Derived`], never a field a
/// caller sets.
pub struct Outcome<'a> {
    pub run_id: &'a str,
    pub host: &'a str,
    /// The candidate digest the review ran against.
    pub candidate: &'a str,
    pub base: &'a str,
    pub stages: &'a [Stage],
    pub findings: &'a [Finding],
    /// Findings the verifier rejected. They appear only in `latest.json`.
    pub rejected: &'a [Finding],
    pub settings_ignored: &'a [String],
    pub ignored_files_not_copied: &'a [String],
    /// Nested Git repositories and worktrees the candidate digest skips.
    pub nested_repositories: &'a [String],
    pub derived: &'a Derived,
}

/// Where `--record` writes the evidence file the Stop gate reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EvidenceTarget {
    Feature(String),
    Quick,
}

/// What [`close`] wrote.
#[derive(Debug)]
pub struct Closed {
    pub verdict: Verdict,
    pub latest: PathBuf,
    /// The report path relative to the project root.
    pub report: String,
    pub verdict_file: PathBuf,
    pub evidence: Option<PathBuf>,
}

fn values(findings: &[Finding]) -> Value {
    Value::Array(findings.iter().map(Finding::to_value).collect())
}

fn strings(items: &[String]) -> Value {
    Value::Array(items.iter().map(|s| json!(s)).collect())
}

/// The `review` definition of `contracts/review.schema.json`.
pub fn result_json(o: &Outcome) -> Value {
    let mut m = Map::new();
    m.insert("v".into(), json!(1));
    m.insert("run_id".into(), json!(o.run_id));
    m.insert("host".into(), json!(o.host));
    m.insert(
        "candidate".into(),
        json!({ "digest": o.candidate, "base": o.base }),
    );
    m.insert("verdict".into(), json!(o.derived.verdict.as_str()));
    if let Some(reason) = &o.derived.reason {
        m.insert("reason".into(), json!(reason));
    }
    m.insert(
        "stages".into(),
        Value::Array(o.stages.iter().map(Stage::to_value).collect()),
    );
    m.insert("findings".into(), values(o.findings));
    if !o.rejected.is_empty() {
        m.insert("rejected".into(), values(o.rejected));
    }
    if !o.settings_ignored.is_empty() {
        m.insert("settings_ignored".into(), strings(o.settings_ignored));
    }
    if !o.ignored_files_not_copied.is_empty() {
        m.insert(
            "ignored_files_not_copied".into(),
            strings(o.ignored_files_not_copied),
        );
    }
    if !o.nested_repositories.is_empty() {
        m.insert("nested_repositories".into(), strings(o.nested_repositories));
    }
    Value::Object(m)
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn cell(text: &str) -> String {
    one_line(text).replace('|', "\\|")
}

fn stage_line(stage: &Stage) -> String {
    let id = stage.id.as_str();
    match &stage.outcome {
        StageOutcome::Ran => format!("- {id}: ran"),
        StageOutcome::CouldNotRun(r) => format!("- {id}: could_not_run ({})", one_line(r)),
        StageOutcome::Skipped(r) => format!("- {id}: skipped ({})", one_line(r)),
    }
}

fn first_evidence(f: &Finding) -> (&str, u64) {
    f.evidence
        .first()
        .map_or(("", 0), |e| (e.file.as_str(), e.line))
}

fn finding_order(a: &Finding, b: &Finding) -> Ordering {
    (a.pre_existing, a.severity, first_evidence(a).1, &a.id).cmp(&(
        b.pre_existing,
        b.severity,
        first_evidence(b).1,
        &b.id,
    ))
}

fn finding_lines(f: &Finding) -> Vec<String> {
    let (_, line) = first_evidence(f);
    let mut head = format!(
        "- {} `{}` ({}, {}) line {line}: {}",
        f.severity.as_str(),
        f.id,
        f.stage.as_str(),
        f.category.as_str(),
        one_line(&f.summary)
    );
    if f.pre_existing {
        head.push_str(" [pre-existing]");
    }
    if f.acknowledged {
        head.push_str(" [acknowledged]");
    }
    if f.verdict != FindingVerdict::Confirmed {
        head.push_str(&format!(" [{}]", f.verdict.as_str()));
    }
    let mut lines = vec![head];
    for extra in f.evidence.iter().skip(1) {
        lines.push(format!("  - also {}:{}", extra.file, extra.line));
    }
    if f.verdict == FindingVerdict::Disputed {
        if let Some(check) = &f.check {
            lines.push(format!("  - Check: {}", one_line(check)));
        }
    }
    if let Some(fix) = &f.fix_prompt {
        lines.push(format!("  - Fix: {}", one_line(fix)));
    }
    lines
}

/// The group order key: files with a live finding first, then the most severe
/// finding, then the file name.
fn group_key(findings: &[&Finding], file: &str) -> (bool, Severity, String) {
    let all_pre = findings.iter().all(|f| f.pre_existing);
    let worst = findings
        .iter()
        .map(|f| f.severity)
        .min()
        .unwrap_or(Severity::CouldFix);
    (all_pre, worst, file.to_string())
}

fn requirement_table(out: &mut Vec<String>, findings: &[&Finding]) {
    out.push("## Requirements (S-1)".into());
    out.push(String::new());
    out.push("| Requirement | Severity | Verdict | Where | Summary |".into());
    out.push("| --- | --- | --- | --- | --- |".into());
    for f in findings {
        let (file, line) = first_evidence(f);
        out.push(format!(
            "| {} | {} | {} | {} | {} |",
            cell(&f.id),
            f.severity.as_str(),
            f.verdict.as_str(),
            cell(&format!("{file}:{line}")),
            cell(&f.summary)
        ));
        if f.verdict == FindingVerdict::Disputed {
            if let Some(check) = &f.check {
                out.push(format!("| | | | Check | {} |", cell(check)));
            }
        }
    }
    out.push(String::new());
}

/// The human-readable report. Rejected findings never appear here.
pub fn report_md(o: &Outcome) -> String {
    let mut out: Vec<String> = Vec::new();
    out.push(format!("# Review: {}", o.derived.verdict.as_str()));
    out.push(String::new());
    out.push(format!("**Verdict:** {}", o.derived.verdict.as_str()));
    if let Some(reason) = &o.derived.reason {
        out.push(format!("**Reason:** {}", one_line(reason)));
    }
    out.push(format!("**Reviewed candidate:** `{}`", o.candidate));
    out.push(format!(
        "**Base:** `{}` | **Run:** `{}` | **Host:** {}",
        o.base, o.run_id, o.host
    ));
    out.push(String::new());
    out.push("## Stages".into());
    out.push(String::new());
    out.extend(o.stages.iter().map(stage_line));
    out.push(String::new());

    let (mut s1, code): (Vec<&Finding>, Vec<&Finding>) =
        o.findings.iter().partition(|f| f.stage == StageId::S1);
    out.push("## Findings".into());
    out.push(String::new());
    if o.findings.is_empty() {
        out.push("No findings.".into());
        out.push(String::new());
    }
    let mut groups: Vec<(String, Vec<&Finding>)> = Vec::new();
    for f in code {
        let file = first_evidence(f).0.to_string();
        match groups.iter_mut().find(|(name, _)| *name == file) {
            Some((_, list)) => list.push(f),
            None => groups.push((file, vec![f])),
        }
    }
    for (_, list) in &mut groups {
        list.sort_by(|a, b| finding_order(a, b));
    }
    groups.sort_by_key(|(file, list)| group_key(list, file));
    for (file, list) in &groups {
        out.push(format!("### {file}"));
        out.push(String::new());
        for f in list {
            out.extend(finding_lines(f));
        }
        out.push(String::new());
    }
    if !s1.is_empty() {
        s1.sort_by(|a, b| finding_order(a, b));
        requirement_table(&mut out, &s1);
    }

    out.push("## Review details".into());
    out.push(String::new());
    let list = |label: &str, items: &[String], out: &mut Vec<String>| {
        if items.is_empty() {
            out.push(format!("- {label}: none"));
        } else {
            out.push(format!("- {label}:"));
            out.extend(items.iter().map(|i| format!("  - {}", one_line(i))));
        }
    };
    list("Settings ignored", o.settings_ignored, &mut out);
    list(
        "Ignored files not copied",
        o.ignored_files_not_copied,
        &mut out,
    );
    list(
        "Nested repositories skipped",
        o.nested_repositories,
        &mut out,
    );
    out.push(String::new());
    out.join("\n")
}

fn candidate_ok(candidate: &str) -> bool {
    candidate.strip_prefix("git-object:").is_some_and(|h| {
        (40..=64).contains(&h.len()) && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}

fn verdict_line(verdict: Verdict, candidate: &str) -> String {
    format!(
        "{{\"verdict\":\"{}\",\"candidate\":\"{candidate}\"}}\n",
        verdict.as_str()
    )
}

fn evidence_doc(
    verdict: &str,
    reason: Option<&str>,
    run: &str,
    candidate: &str,
    report: &str,
) -> String {
    let why = reason.map_or(String::new(), |r| format!(": {}", one_line(r)));
    format!(
        "---\nverdict: {verdict}\nrun: {run}\ncandidate: {candidate}\n---\n# Review evidence\n{verdict}{why}. Report: {report}\n"
    )
}

fn evidence_text(o: &Outcome, report: &str) -> String {
    evidence_doc(
        o.derived.verdict.as_str(),
        o.derived.reason.as_deref(),
        o.run_id,
        o.candidate,
        report,
    )
}

pub(crate) struct Receipt {
    pub run: String,
    pub verdict: String,
    candidate: String,
}

pub(crate) fn regular_record(
    paths: &FlowPaths,
    path: &std::path::Path,
) -> Result<Option<String>, String> {
    confined(paths, path)?;
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => fs::read_to_string(path)
            .map(Some)
            .map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        _ => Err(format!("invalid review record {}", path.display())),
    }
}

/// Read the recorded run pointer without updating the receipt or the repository.
pub(crate) fn read_receipt(paths: &FlowPaths, feature: &str) -> Result<Option<Receipt>, String> {
    let path = paths
        .evidence_dir()
        .join(evidence_file(&EvidenceTarget::Feature(feature.into()))?);
    let Some(body) = regular_record(paths, &path)? else {
        return Ok(None);
    };
    let mut lines = body.lines();
    let (Some("---"), Some(verdict), Some(run), Some(candidate), Some("---")) = (
        lines.next(),
        lines.next(),
        lines.next(),
        lines.next(),
        lines.next(),
    ) else {
        return Ok(None);
    };
    let verdict = verdict
        .strip_prefix("verdict: ")
        .filter(|v| Verdict::parse(v).is_some());
    let run = run.strip_prefix("run: ");
    let candidate = candidate
        .strip_prefix("candidate: ")
        .filter(|d| candidate_ok(d));
    Ok(match (verdict, run, candidate) {
        (Some(verdict), Some(run), Some(candidate)) => Some(Receipt {
            run: run.into(),
            verdict: verdict.into(),
            candidate: candidate.into(),
        }),
        _ => None,
    })
}

fn stage_artifact_hashes(
    paths: &FlowPaths,
    dir: &std::path::Path,
    verdict: Verdict,
) -> Result<BTreeMap<&'static str, String>, String> {
    let mut stages = BTreeMap::new();
    for id in StageId::ALL {
        let name = id.as_str();
        let body = regular_record(paths, &dir.join("stages").join(format!("{name}.json")))?
            .ok_or_else(|| format!("guided review stage {name} is missing"))?;
        let report: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
        let stage = Stage::from_value(&report)?;
        if report["v"] != 1
            || stage.id != id
            || !report["findings"].is_array()
            || !report["human_checks"].is_array()
            || (verdict == Verdict::Passed
                && id != StageId::S3
                && stage.outcome != StageOutcome::Ran)
        {
            return Err(format!("invalid guided review stage {name}"));
        }
        stages.insert(name, hash_bytes(body.as_bytes()));
    }
    Ok(stages)
}

fn artifact_seal(
    run: &str,
    binding: &GuidedIdentity,
    latest: String,
    report: String,
    stages: &BTreeMap<&'static str, String>,
) -> Value {
    json!({
        "v":1, "run_id":run, "binding":hash_bytes(binding.json().to_string().as_bytes()),
        "latest":latest, "report":report, "stages":stages,
    })
}

fn artifact_manifest(
    paths: &FlowPaths,
    dir: &std::path::Path,
    run: &str,
    binding: &GuidedIdentity,
    verdict: Verdict,
) -> Result<(Value, Value), String> {
    let latest = regular_record(paths, &dir.join("latest.json"))?.ok_or("review result missing")?;
    let result: Value = serde_json::from_str(&latest).map_err(|e| e.to_string())?;
    let stages = stage_artifact_hashes(paths, dir, verdict)?;
    let report =
        regular_record(paths, &dir.join("report.md"))?.ok_or("guided review report missing")?;
    let manifest = artifact_seal(
        run,
        binding,
        hash_bytes(latest.as_bytes()),
        hash_bytes(report.as_bytes()),
        &stages,
    );
    Ok((manifest, result))
}

pub(crate) fn verify_receipt(
    paths: &FlowPaths,
    dir: &std::path::Path,
    receipt: &Receipt,
    status: &Value,
    binding: &GuidedIdentity,
) -> Result<(), String> {
    let result = verify_bound_result(paths, dir, &receipt.run, status, binding)?;
    if receipt.verdict != result["verdict"].as_str().unwrap_or_default()
        || receipt.candidate != binding.candidate.digest
    {
        return Err("the evidence receipt disagrees with the completed guided verdict".into());
    }
    Ok(())
}

pub(crate) fn verify_bound_result(
    paths: &FlowPaths,
    dir: &std::path::Path,
    run: &str,
    status: &Value,
    binding: &GuidedIdentity,
) -> Result<Value, String> {
    let verdict = status["verdict"]
        .as_str()
        .and_then(Verdict::parse)
        .ok_or("guided result has no verdict")?;
    let (manifest, result) = artifact_manifest(paths, dir, run, binding, verdict)?;
    let seal = regular_record(paths, &dir.join("guided-result.json"))?
        .ok_or("guided result metadata missing")?;
    let seal: Value = serde_json::from_str(&seal).map_err(|e| e.to_string())?;
    let candidate = json!({"digest":binding.candidate.digest,"base":binding.candidate.merge_base});
    if seal != manifest
        || status["state"] != "done"
        || status["run_id"] != run
        || status["guided"] != binding.json()
        || status["feature"] != binding.feature
        || status["host"] != binding.host
        || result["host"] != binding.host
        || result["run_id"] != run
        || result["verdict"] != verdict.as_str()
        || status["candidate"] != candidate
        || result["candidate"] != candidate
        || regular_record(paths, &dir.join("verdict.json"))?.as_deref()
            != Some(&verdict_line(verdict, &binding.candidate.digest))
    {
        return Err("the recorded review does not identify a completed guided verdict".into());
    }
    if verdict == Verdict::Passed
        && !["S-1", "S-2"].into_iter().all(|id| {
            result["stages"].as_array().is_some_and(|stages| {
                stages
                    .iter()
                    .any(|stage| stage["id"] == id && stage["outcome"] == "ran")
            })
        })
    {
        return Err("a passing guided review requires S-1 and S-2".into());
    }
    Ok(result)
}

/// Write the evidence file for a run that already closed, from its stored
/// `latest.json`. The verdict is the one the engine derived and stored; the
/// caller supplies none. Used when a request finds an existing run for an
/// unchanged candidate.
pub fn record_existing(
    paths: &FlowPaths,
    run_dir: &std::path::Path,
    target: &EvidenceTarget,
) -> Result<PathBuf, String> {
    let name = evidence_file(target)?;
    let path = paths.evidence_dir().join(name);
    confined(paths, &path)?;
    let text = fs::read_to_string(run_dir.join("latest.json"))
        .map_err(|e| format!("{}: {e}", run_dir.join("latest.json").display()))?;
    let doc: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let field = |k: &str| doc[k].as_str().map(str::to_string);
    let verdict = field("verdict")
        .filter(|v| Verdict::parse(v).is_some())
        .ok_or("latest.json has no verdict")?;
    let run = field("run_id").ok_or("latest.json has no run_id")?;
    let candidate = doc["candidate"]["digest"]
        .as_str()
        .filter(|c| candidate_ok(c))
        .ok_or("latest.json has no candidate digest")?
        .to_string();
    let report_abs = run_dir.join("report.md");
    let report = report_abs
        .strip_prefix(paths.root())
        .unwrap_or(&report_abs)
        .to_string_lossy()
        .into_owned();
    let dir = path.parent().ok_or("missing evidence parent")?;
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let body = evidence_doc(
        &verdict,
        field("reason").as_deref(),
        &run,
        &candidate,
        &report,
    );
    write_atomic(&path, body.as_bytes()).map_err(|e| e.to_string())?;
    Ok(path)
}

fn evidence_file(target: &EvidenceTarget) -> Result<String, String> {
    match target {
        EvidenceTarget::Quick => Ok("quick.md".into()),
        EvidenceTarget::Feature(name) if super::finding::id_ok(name) => {
            Ok(format!("feature-{name}.md"))
        }
        EvidenceTarget::Feature(name) => Err(format!("{name:?} is not a usable feature name")),
    }
}

/// Close a run: write `latest.json` and `report.md`, then `verdict.json`, then,
/// only when `record` is given, the evidence file, so that file is the newest
/// the run wrote. The status is finished last with the derived verdict.
pub fn close(
    handle: &RunHandle,
    paths: &FlowPaths,
    o: &Outcome,
    record: Option<&EvidenceTarget>,
) -> Result<Closed, String> {
    close_bound(handle, paths, o, record, None)
}

pub(crate) fn close_bound(
    handle: &RunHandle,
    paths: &FlowPaths,
    o: &Outcome,
    record: Option<&EvidenceTarget>,
    guided: Option<(&GuidedIdentity, &BTreeMap<&'static str, String>)>,
) -> Result<Closed, String> {
    if handle.id() != o.run_id {
        return Err(format!(
            "the outcome is for {}, not for run {}",
            o.run_id,
            handle.id()
        ));
    }
    if !candidate_ok(o.candidate) {
        return Err(format!("{:?} is not a candidate digest", o.candidate));
    }
    let evidence_name = record.map(evidence_file).transpose()?;
    let evidence_path = match &evidence_name {
        Some(name) => {
            let path = paths.evidence_dir().join(name);
            confined(paths, &path)?;
            Some(path)
        }
        None => None,
    };

    let report = report_md(o);
    let result = result_json(o);
    let seal = if let Some((binding, emitted_stages)) = guided {
        let written_stages = stage_artifact_hashes(paths, handle.dir(), o.derived.verdict)?;
        if written_stages != *emitted_stages {
            return Err("guided review stage artifacts changed before close".into());
        }
        let latest_hash = handle.write_hashed_immutable("latest.json", &result)?;
        Some(artifact_seal(
            handle.id(),
            binding,
            latest_hash,
            hash_bytes(report.as_bytes()),
            emitted_stages,
        ))
    } else {
        handle.write_immutable("latest.json", &result)?;
        None
    };
    handle.write_immutable_text("report.md", &report)?;
    if let Some(seal) = seal {
        handle.write_immutable("guided-result.json", &seal)?;
    }
    handle.write_immutable_text(
        "verdict.json",
        &verdict_line(o.derived.verdict, o.candidate),
    )?;

    let report_abs = handle.dir().join("report.md");
    let report = report_abs
        .strip_prefix(paths.root())
        .unwrap_or(&report_abs)
        .to_string_lossy()
        .into_owned();

    if let Some(path) = &evidence_path {
        let dir = path.parent().ok_or("missing evidence parent")?;
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        write_atomic(path, evidence_text(o, &report).as_bytes()).map_err(|e| e.to_string())?;
    }

    handle.finish(
        RunState::Done,
        Some(o.derived.verdict),
        o.derived.reason.as_deref(),
        Some(&report),
    )?;
    Ok(Closed {
        verdict: o.derived.verdict,
        latest: handle.dir().join("latest.json"),
        report,
        verdict_file: handle.dir().join("verdict.json"),
        evidence: evidence_path,
    })
}
