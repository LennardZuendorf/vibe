//! `vibe-flow`: the flow half's core — the cursor, the write policy and the
//! state machine.
//!
//! Layout resolution lives in one place ([`paths::FlowPaths`]); every other
//! module is pure or takes its paths as an argument.

pub mod active_rules;
pub mod agents_md;
pub mod blocks;
pub mod candidate;
pub mod cli;
pub mod cmd;
pub mod content;
pub mod cursor;
pub mod debug;
pub mod dispatch;
pub mod doctor;
pub mod doctrine;
pub mod emit;
pub mod hook;
pub mod init;
pub mod inject;
pub mod ledger;
pub mod machine;
pub mod orders;
pub mod paths;
pub mod payload;
pub mod policy;
pub mod requires;
pub mod review;
pub mod runtime;
pub mod simplify;
mod spec_tool;
pub mod status;
