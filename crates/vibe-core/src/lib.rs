//! Shared internals for the vibe tools.
//!
//! Holds no tool vocabulary: no flow state names, no spec paths, no
//! instruct channel names. Tools pass those in.
pub mod dirs;
pub mod error;
pub mod exit;
pub mod fs;
pub mod glob;
pub mod json;
pub mod lock;
pub mod markers;
pub mod scope;
pub mod shell;
pub mod slug;
pub mod testpriv;
pub mod testscratch;

pub use error::{Error, Result};

/// The identity probe: `vibe` decides whether the `vibe-flow` it is about to run as its release
/// gate is its own engine by asking it this one argument and reading one marked line, never by
/// trusting a path. Every binary this workspace builds is taught to answer, because the check
/// that guards the gate refuses a candidate that cannot — and a genuine build of our engine that
/// stayed silent there was refused as a stranger.
pub const MULTICALL_PROBE: &str = "--vibe-multicall";

/// The first word the identity probe prints, followed by the answering build's version.
pub const MULTICALL_MARKER: &str = "vibe-multicall";
