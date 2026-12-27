//! One `vibe-spec` call with a deadline. `vibe-flow` never links `vibe-spec`.

use std::path::Path;
use std::time::Duration;

use crate::review::spawn::{Answer, SpawnRequest, spawn};

/// Runs `vibe-spec <args>` at `root`. `Err` means it did not answer: missing, broken or
/// past `deadline`. A refusal is an `Ok` answer that is not a success.
pub(crate) fn call(
    root: &Path,
    args: &[&str],
    vars: &[(String, String)],
    deadline: Duration,
) -> Result<Answer, String> {
    spawn(&SpawnRequest {
        program: "vibe-spec".into(),
        args: args.iter().map(|a| (*a).into()).collect(),
        cwd: root.to_path_buf(),
        deadline,
        parent_env: vars.to_vec(),
        auth_env: Vec::new(),
        stdin_text: None,
        set_env: Vec::new(),
        step_cap: None,
    })
    .map_err(|e| format!("vibe-spec did not answer: {e}"))
}
