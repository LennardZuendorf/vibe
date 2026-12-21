//! Task workspaces: one folder holding a worktree per repository, plus the task's spec.
pub mod archive;
pub mod bootstrap;
pub(crate) mod delivery;
pub mod git;
pub mod guard;
pub mod id;
pub mod instructions;
pub mod layout;
pub mod lessons;
pub(super) mod register;
pub mod registry;
pub mod remove;
pub mod residue;
pub mod start;
pub mod status;
