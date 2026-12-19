//! Repository maintenance logic for speakmux, driven by the `cargo xtask` command.

pub mod check;
pub mod cli;
pub mod discover;
pub(crate) mod evidence;
pub mod generate;
pub mod testlist;
pub mod web;
