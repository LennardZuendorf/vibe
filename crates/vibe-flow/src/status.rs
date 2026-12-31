//! `vibe-flow status` (conductor-role Task 2.5).
//!
//! A read-only, line-oriented snapshot of the conductor's position:
//! `state`, `feature`, `next`, `delegate`, `tier`, `artifact`, `evidence`.
//! Always exits 0. An absent cursor is idle; a *present* invalid cursor is
//! reported as `state: invalid` plus the reason. [`facts`] is shared with
//! `dispatch`.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::Value;

use crate::cmd::Outcome;
use crate::cursor::read_cursor;
use crate::hook::diagnostic_value;
use crate::machine::Machine;
use crate::orders::orders_text;
use crate::paths::FlowPaths;

const EVIDENCE_PREFIX: &str = ".vibe/run/flow/evidence/";
const WALK_LIMIT: usize = 5000;

/// The resolved facts for a valid cursor.
#[derive(Debug, Clone)]
pub struct Facts {
    pub state: String,
    pub feature: String,
    pub next: Vec<String>,
    pub delegate: String,
    pub tier: String,
    pub artifact: String,
    pub evidence: String,
    pub orders: String,
    pub writes: Vec<String>,
}

/// `<feature>` is the only interpolation; no feature leaves it in place.
pub fn interpolate(text: &str, feature: Option<&str>) -> String {
    match feature {
        Some(feature) => text.replace("<feature>", feature),
        None => text.to_string(),
    }
}

/// The tier an orders block names: the first `(light|worker|strong` or model-name token.
pub fn tier_of(orders: &str) -> &'static str {
    let bytes = orders.as_bytes();
    for (index, _) in orders.match_indices('(') {
        let rest = &orders[index + 1..];
        for tier in ["light", "worker", "strong", "haiku", "sonnet", "opus"] {
            if rest.starts_with(tier) {
                let after = bytes.get(index + 1 + tier.len()).copied();
                let word = after.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_');
                if !word {
                    return tier;
                }
            }
        }
    }
    "none"
}

#[derive(Clone, Copy)]
enum Tok {
    Lit(char),
    One,
    Star,
    Deep,
    DeepSlash,
}

fn glob_tokens(pattern: &str) -> Vec<Tok> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '*' if chars.get(i + 1) == Some(&'*') => {
                i += 1;
                if chars.get(i + 1) == Some(&'/') {
                    i += 1;
                    out.push(Tok::DeepSlash);
                } else {
                    out.push(Tok::Deep);
                }
            }
            '*' => out.push(Tok::Star),
            '?' => out.push(Tok::One),
            ch => out.push(Tok::Lit(ch)),
        }
        i += 1;
    }
    out
}

fn glob_here(tokens: &[Tok], text: &[char]) -> bool {
    let Some((first, rest)) = tokens.split_first() else {
        return text.is_empty();
    };
    match first {
        Tok::Lit(ch) => text.first() == Some(ch) && glob_here(rest, &text[1..]),
        Tok::One => text.first().is_some_and(|c| *c != '/') && glob_here(rest, &text[1..]),
        Tok::Star => {
            let run = text.iter().take_while(|c| **c != '/').count();
            (0..=run).any(|n| glob_here(rest, &text[n..]))
        }
        Tok::Deep => (0..=text.len()).any(|n| glob_here(rest, &text[n..])),
        Tok::DeepSlash => {
            if glob_here(rest, text) {
                return true;
            }
            text.iter()
                .enumerate()
                .filter(|(_, c)| **c == '/')
                .any(|(n, _)| glob_here(rest, &text[n + 1..]))
        }
    }
}

fn glob_matches(pattern: &str, path: &str) -> bool {
    let text: Vec<char> = path.chars().collect();
    glob_here(&glob_tokens(pattern), &text)
}

fn walk(dir: &Path, rel: &str, visit: &dyn Fn(&str) -> bool, budget: &mut usize) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        if *budget == 0 {
            return false;
        }
        *budget -= 1;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name == "node_modules" {
            continue;
        }
        let child = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        if visit(&child) {
            return true;
        }
        let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if is_dir && walk(&dir.join(&name), &child, visit, budget) {
            return true;
        }
    }
    false
}

fn artifact_present(root: &Path, pattern: &str) -> bool {
    let clean = pattern.split('#').next().unwrap_or("");
    if !clean.contains(['*', '?']) {
        return root.join(clean).exists();
    }
    let fixed: Vec<&str> = clean
        .split('/')
        .take_while(|segment| !segment.contains(['*', '?']))
        .collect();
    let base = fixed.join("/");
    let stripped = clean.strip_suffix("/**").unwrap_or(clean);
    let prefix = format!("{stripped}/");
    let visit = |rel: &str| {
        glob_matches(clean, rel) || (stripped != clean && rel.starts_with(prefix.as_str()))
    };
    let mut budget = WALK_LIMIT;
    walk(&root.join(&base), &base, &visit, &mut budget)
}

/// The first `.vibe/run/flow/evidence/<name>.md` path an orders block names.
fn receipt_in(orders: &str) -> Option<String> {
    for (start, _) in orders.match_indices(EVIDENCE_PREFIX) {
        let tail = &orders[start + EVIDENCE_PREFIX.len()..];
        let run_len = tail
            .find(|c: char| c.is_whitespace() || c == ')')
            .unwrap_or(tail.len());
        let run = &tail[..run_len];
        if let Some(at) = run.rfind(".md")
            && at >= 1
        {
            return Some(format!("{EVIDENCE_PREFIX}{}", &run[..at + 3]));
        }
    }
    None
}

fn front_matter_verdict(text: &str) -> Option<String> {
    let body = text
        .strip_prefix("---\r\n")
        .or_else(|| text.strip_prefix("---\n"))?;
    let end = body.find("\n---")?;
    let group = body[..end].strip_suffix('\r').unwrap_or(&body[..end]);
    let mut offset = 0;
    for line in group.split('\n') {
        if line.starts_with("verdict:") {
            let after = &group[offset + "verdict:".len()..];
            let value: String = after
                .trim_start()
                .chars()
                .take_while(|c| !c.is_whitespace())
                .collect();
            if !value.is_empty() {
                return Some(value);
            }
        }
        offset += line.len() + 1;
    }
    None
}

/// The first copy of `receipt` that states a verdict, and that verdict.
fn judged(paths: &FlowPaths, receipt: &str) -> Option<(PathBuf, String)> {
    let name = Path::new(receipt)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let candidates = [
        paths.root().join(receipt),
        paths.data_dir().join("evidence").join(name),
    ];
    for file in candidates {
        // Opening a pipe would wait for a writer.
        if !std::fs::metadata(&file).is_ok_and(|meta| meta.is_file()) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        if let Some(verdict) = front_matter_verdict(&text) {
            return Some((file, verdict));
        }
    }
    None
}

/// A review receipt: its verdict and when it was last written.
#[derive(Debug, Clone)]
pub struct Receipt {
    pub verdict: String,
    pub written: SystemTime,
}

/// `vibe-spec`'s feature name rule, `^[a-z0-9]([a-z0-9-]*[a-z0-9])?$`.
fn is_slug(name: &str) -> bool {
    let edge = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    name.starts_with(edge) && name.ends_with(edge) && name.chars().all(|c| edge(c) || c == '-')
}

/// The review receipt that the orders of `state` name, for `feature`. A feature
/// that is not a slug is not put in a path, as it could name another file: a
/// receipt that is named after the feature is then none.
pub fn receipt(paths: &FlowPaths, state: &str, feature: Option<&str>) -> Option<Receipt> {
    let slug = feature.filter(|f| is_slug(f));
    let feature = slug.map_or(Value::Null, Value::from);
    let named = receipt_in(&orders_text(paths, state, &feature))?;
    if named.contains("<feature>") {
        return None;
    }
    let (file, verdict) = judged(paths, &named)?;
    let written = std::fs::metadata(file).ok()?.modified().ok()?;
    Some(Receipt { verdict, written })
}

fn strings(entry: Option<&Value>, key: &str) -> Vec<String> {
    entry
        .and_then(|state| state.get(key))
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// The facts for the resolved cursor, or the reason a present cursor is invalid.
pub fn facts(paths: &FlowPaths) -> Result<Facts, String> {
    let cursor = read_cursor(paths)?;
    let state = cursor.state.clone();
    let feature = cursor
        .feature
        .as_str()
        .filter(|text| !text.is_empty())
        .map(str::to_string);
    let machine = Machine::load_paths(paths).ok();
    let entry = machine
        .as_ref()
        .and_then(|machine| machine.state_of(&state));
    let orders = orders_text(paths, &state, &cursor.feature);
    let delegates = strings(entry, "delegates");
    let writes = strings(entry, "writes");
    let next = strings(entry, "next");

    let artifact = match writes.first() {
        None => "n/a".to_string(),
        Some(first) => {
            let pattern = interpolate(first, feature.as_deref());
            if artifact_present(paths.root(), &pattern) {
                "present".to_string()
            } else {
                "absent".to_string()
            }
        }
    };
    let evidence = receipt_in(&orders)
        .and_then(|receipt| judged(paths, &receipt))
        .map_or_else(|| "none".to_string(), |(_, verdict)| verdict);
    Ok(Facts {
        state,
        feature: feature.unwrap_or_else(|| "none".to_string()),
        next,
        delegate: delegates
            .first()
            .cloned()
            .unwrap_or_else(|| "none".to_string()),
        tier: tier_of(&orders).to_string(),
        artifact,
        evidence,
        orders,
        writes,
    })
}

/// The line for a last ledger event that left `feature.compound` without a wrap-up.
fn skipped_wrap_up(paths: &FlowPaths) -> Option<String> {
    let live = paths.ledger_path();
    let text = std::fs::read_to_string(&live).ok()?;
    let parse = |line: &str| serde_json::from_str::<Value>(line).ok();
    let mut events = text.lines().rev().filter_map(parse);
    let last = events.next()?;
    if last["from"] != "feature.compound" || last["to"] != "idle" || last.get("compound").is_some()
    {
        return None;
    }
    // The abort clears the feature: the move into the wrap-up still names it.
    let older = std::fs::read_to_string(crate::ledger::rotated_path(&live)).unwrap_or_default();
    let feature = events
        .chain(older.lines().rev().filter_map(parse))
        .find(|event| event["to"] == "feature.compound")
        .and_then(|event| event["feature"].as_str().map(diagnostic_value))
        .unwrap_or_else(|| "a feature".to_string());
    Some(format!(
        "unfinished: {feature} left feature.compound without `vibe flow compound`; nothing is open if it was wrapped up by hand\n"
    ))
}

/// `status`: always exits 0.
pub fn run(paths: &FlowPaths) -> Outcome {
    if let Some(note) = crate::cursor::task_member_note(paths) {
        return Outcome::new(0, format!("{note}\n"), String::new());
    }
    let stdout = match facts(paths) {
        Err(reason) => format!("state: invalid\nreason: {reason}\n"),
        Ok(facts) => {
            let next = if facts.next.is_empty() {
                "none".to_string()
            } else {
                facts.next.join(",")
            };
            format!(
                "state: {}\nfeature: {}\nnext: {next}\ndelegate: {}\ntier: {}\nartifact: {}\nevidence: {}\n{}",
                facts.state,
                facts.feature,
                facts.delegate,
                facts.tier,
                facts.artifact,
                facts.evidence,
                skipped_wrap_up(paths).unwrap_or_default()
            )
        }
    };
    Outcome::new(0, stdout, String::new())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::{front_matter_verdict, glob_matches, receipt, receipt_in, tier_of};
    use crate::paths::{Env, FlowPaths};

    struct NoEnv;

    impl Env for NoEnv {
        fn get(&self, _: &str) -> Option<String> {
            None
        }
    }

    fn flow_repo(name: &str) -> (vibe_core::testscratch::Scratch, FlowPaths) {
        let root = vibe_core::testscratch::scratch("vibe-flow", name);
        let data = root.join(".agents/flow");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(
            data.join("state-machine.json"),
            r#"{"states": {
                "feature.verify": {"inject": "evidence .vibe/run/flow/evidence/feature-<feature>.md"},
                "quick.verify": {"inject": "evidence .vibe/run/flow/evidence/quick.md"},
                "feature.impl": {"inject": "build it"}
            }}"#,
        )
        .unwrap();
        let evidence = root.join(".vibe/run/flow/evidence");
        std::fs::create_dir_all(&evidence).unwrap();
        std::fs::write(
            evidence.join("feature-login.md"),
            "---\nverdict: passed\n---\n",
        )
        .unwrap();
        let paths = FlowPaths::resolve(Some(&root), None, &root, &NoEnv);
        (root, paths)
    }

    #[test]
    fn a_receipt_carries_its_verdict_and_time() {
        let (root, paths) = flow_repo("receipt");
        let written = std::fs::metadata(root.join(".vibe/run/flow/evidence/feature-login.md"))
            .unwrap()
            .modified()
            .unwrap();
        let found = receipt(&paths, "feature.verify", Some("login")).unwrap();
        assert_eq!(found.verdict, "passed");
        assert_eq!(found.written, written);
    }

    #[cfg(unix)]
    #[test]
    fn a_pipe_in_place_of_a_receipt_is_no_receipt() {
        let (root, paths) = flow_repo("receipt-fifo");
        let file = root.join(".vibe/run/flow/evidence/feature-login.md");
        std::fs::remove_file(&file).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&file).status();
        assert!(made.unwrap().success());
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(receipt(&paths, "feature.verify", Some("login")).is_none());
        });
        let limit = std::time::Duration::from_secs(10);
        assert_eq!(receiver.recv_timeout(limit), Ok(true));
    }

    #[test]
    fn a_state_without_a_receipt_has_none() {
        let (_root, paths) = flow_repo("no-receipt");
        assert!(receipt(&paths, "feature.impl", Some("login")).is_none());
        assert!(receipt(&paths, "feature.verify", Some("other")).is_none());
        assert!(receipt(&paths, "feature.verify", None).is_none());
    }

    #[test]
    fn a_feature_that_is_not_a_slug_has_no_receipt() {
        let (root, paths) = flow_repo("escaping-receipt");
        let evidence = root.join(".vibe/run/flow/evidence");
        for (dir, file) in [("feature-..", "x.md"), ("feature-a", "b.md")] {
            std::fs::create_dir_all(evidence.join(dir)).unwrap();
            std::fs::write(evidence.join(dir).join(file), "---\nverdict: passed\n---\n").unwrap();
        }
        std::fs::write(evidence.join("feature-..md"), "---\nverdict: passed\n---\n").unwrap();
        for feature in [
            "../x",
            "a/b",
            "..",
            "a\\b",
            "",
            "login.md x",
            "a b",
            "a)",
            ".",
            "-login",
            "login-",
            "Login",
        ] {
            assert!(
                receipt(&paths, "feature.verify", Some(feature)).is_none(),
                "{feature}"
            );
        }
        for feature in ["7", "a--b", "login-2"] {
            let file = evidence.join(format!("feature-{feature}.md"));
            std::fs::write(file, "---\nverdict: passed\n---\n").unwrap();
            assert!(
                receipt(&paths, "feature.verify", Some(feature)).is_some(),
                "{feature}"
            );
        }
    }

    #[test]
    fn a_receipt_that_names_no_feature_takes_any_feature() {
        let (root, paths) = flow_repo("quick-receipt");
        let file = root.join(".vibe/run/flow/evidence/quick.md");
        std::fs::write(file, "---\nverdict: gaps_found\n---\n").unwrap();
        for feature in [None, Some("login"), Some("Fix login"), Some("JIRA-12")] {
            let found = receipt(&paths, "quick.verify", feature);
            let verdict = found.map(|receipt| receipt.verdict);
            assert_eq!(verdict.as_deref(), Some("gaps_found"), "{feature:?}");
        }
    }

    #[test]
    fn tier_reads_the_first_model_token_on_a_word_boundary() {
        assert_eq!(tier_of("delegate x (sonnet) + TDD"), "sonnet");
        assert_eq!(tier_of("a (opus, hard) b"), "opus");
        assert_eq!(tier_of("builder (worker) + TDD"), "worker");
        assert_eq!(tier_of("a (light) b"), "light");
        assert_eq!(tier_of("a (strong) b"), "strong");
        assert_eq!(tier_of("a (workers) b"), "none");
        assert_eq!(tier_of("a (sonnetish) b"), "none");
        assert_eq!(tier_of("no tier"), "none");
    }

    #[test]
    fn glob_star_stays_in_a_segment_and_double_star_crosses() {
        assert!(glob_matches(
            "docs/s/*-w-design.md",
            "docs/s/2026-w-design.md"
        ));
        assert!(!glob_matches(
            "docs/s/*-w-design.md",
            "docs/s/x/2026-w-design.md"
        ));
        assert!(glob_matches(".agents/**", ".agents/flow"));
        assert!(glob_matches("src/**", "src/a/b.rs"));
        assert!(glob_matches("a/**/b", "a/b"));
        assert!(glob_matches("a/**/b", "a/x/y/b"));
    }

    #[test]
    fn receipt_path_stops_at_the_last_md_in_the_run() {
        let orders = "write (.vibe/run/flow/evidence/feature-x.md), then";
        assert_eq!(
            receipt_in(orders).as_deref(),
            Some(".vibe/run/flow/evidence/feature-x.md")
        );
        assert_eq!(receipt_in("no receipt"), None);
    }

    #[test]
    fn verdict_comes_from_the_front_matter_only() {
        assert_eq!(
            front_matter_verdict("---\nverdict: gaps_found\n---\nbody\n").as_deref(),
            Some("gaps_found")
        );
        assert_eq!(front_matter_verdict("verdict: x\n"), None);
        assert_eq!(front_matter_verdict("---\nother: 1\n---\n"), None);
    }
}
