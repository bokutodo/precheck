//! Precheck: pre-commit review of staged changes.
//!
//! The binary in `main.rs` is a thin CLI over this library.

pub mod checks;
pub mod diff;
pub mod git;
pub mod hook;
