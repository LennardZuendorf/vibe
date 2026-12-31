//! The front door's side of the embedded flow tool.
use vibe_core::dirs::Env;

/// Adapts the front door's environment to the flow tool's lookups.
pub(crate) struct FlowEnv<'a>(pub(crate) &'a Env);

impl vibe_flow::paths::Env for FlowEnv<'_> {
    fn get(&self, key: &str) -> Option<String> {
        self.0.var(key).map(str::to_owned)
    }
}
