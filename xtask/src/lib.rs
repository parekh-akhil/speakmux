//! Repository maintenance logic for speakmux, driven by the `cargo xtask` command.

pub mod check;
pub mod cli;
pub mod discover;
pub(crate) mod evidence;
pub mod gen_api;
pub mod generate;
pub mod licences;
pub mod local_engine;
pub mod testlist;
pub mod web;
