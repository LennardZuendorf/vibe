//! `vibe-flow dispatch` (mirrors `commands/dispatch.mjs`; conductor-role
//! Task 2.5): the subagent prompt for the current state. Three labelled
//! sections: `orders:` (verbatim), `model:` and `write surface:`. A state with
//! no delegate prints `no delegate for <state>`. Always exits 0.

use crate::cmd::Outcome;
use crate::paths::FlowPaths;
use crate::status::{facts, interpolate};

/// `dispatch`: always exits 0.
pub fn run(paths: &FlowPaths) -> Outcome {
    match crate::guided::claim_present(paths) {
        Ok(false) => {}
        Ok(true) => {
            return crate::runtime::outcome(Err(
                "guided dispatch requires an explicit run, revision and unit".into(),
            ));
        }
        Err(error) => return crate::runtime::outcome(Err(error)),
    }
    let stdout = match facts(paths) {
        Err(reason) => format!("cannot dispatch: invalid cursor: {reason}\n"),
        Ok(facts) if facts.delegate == "none" => format!("no delegate for {}\n", facts.state),
        Ok(facts) => {
            let feature = (facts.feature != "none").then_some(facts.feature.as_str());
            let surface = if facts.writes.is_empty() {
                "none".to_string()
            } else {
                facts
                    .writes
                    .iter()
                    .map(|write| interpolate(write, feature))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            format!(
                "orders:\n{}\nmodel: {}\nwrite surface: {surface}\n",
                facts.orders, facts.tier
            )
        }
    };
    Outcome::new(0, stdout, String::new())
}

pub(crate) fn guided(
    paths: &FlowPaths,
    run: &str,
    revision: u64,
    unit: &str,
    replace: Option<&str>,
) -> Outcome {
    crate::runtime::outcome(crate::guided::dispatch(paths, run, revision, unit, replace))
}
