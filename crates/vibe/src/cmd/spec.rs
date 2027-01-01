//! Spec entry point for the unified executable and its installed alias.
use std::ffi::OsString;

pub enum Invocation<'a> {
    /// The arguments after `vibe spec`.
    Subcommand(&'a [OsString]),
    /// The complete process argv when this executable is named `vibe-spec`.
    Alias(&'a [OsString]),
}

/// Keep cross-crate orchestration here. Spec owns its parser and the standalone
/// binary can use it without the unified executable's Flow adapters.
pub fn run(invocation: Invocation<'_>) -> u8 {
    let normalized;
    let argv: &[OsString] = match invocation {
        Invocation::Subcommand(args) => {
            if std::env::var_os("VIBE_SPEC_BIN").is_some() {
                eprintln!("vibe: VIBE_SPEC_BIN is deprecated and ignored; spec runs inside vibe");
            }
            normalized = [OsString::from("vibe-spec")]
                .into_iter()
                .chain(args.iter().cloned())
                .collect::<Vec<_>>();
            &normalized
        }
        Invocation::Alias(argv) => argv,
    };
    if argv.get(1).is_some_and(|word| word == "review") {
        return review::run(&argv[1..]);
    }
    if argv.get(1).is_some_and(|word| word == "fix") {
        let options: Vec<_> = argv[2..].iter().take_while(|word| *word != "--").collect();
        let agent = options.iter().any(|word| *word == "--agent");
        if agent
            || options.iter().any(|word| {
                *word == "--apply-plan" || word.to_string_lossy().starts_with("--apply-plan=")
            })
        {
            return repair::run(&argv[1..], agent);
        }
    }
    vibe_spec::run_process_with_policy(argv, Some(&check_policy))
}

fn check_policy(root: &std::path::Path, relative: &str) -> Result<Option<String>, String> {
    use vibe_flow::{
        paths::{FlowPaths, Process},
        policy::{Actor, Verdict, decide_as, load_policy_paths},
    };
    let paths = FlowPaths::resolve(Some(root), None, root, &Process)
        .with_embedded(crate::payload::flow_embedding());
    let cursor = vibe_flow::cursor::read_cursor(&paths)
        .map_err(|why| format!("cannot read Flow cursor: {why}"))?;
    let loaded = load_policy_paths(&paths);
    if !loaded.errors.is_empty() || loaded.policy.rules.is_empty() {
        return Err(format!(
            "no usable Flow policy: {}",
            loaded.errors.join("; ")
        ));
    }
    let decision = decide_as(&loaded.policy, relative, &cursor.state, Some(Actor::Root));
    match decision.verdict {
        Verdict::Allow => Ok(None),
        Verdict::Warn => Ok(Some(decision.reason)),
        Verdict::Block => Err(decision.reason),
    }
}

#[path = "spec_review.rs"]
mod review;

#[path = "spec_repair.rs"]
mod repair;
