//! Shared speakmux types: the provider manifest (its types, its parser and its
//! validation rules) and the speech types, provider traits and provider error
//! that every adapter implements and returns.
//!
//! The `testkit` feature adds the `testkit` module, the conformance kit a
//! provider crate tests itself with. It is off by default.

pub mod manifest;
pub mod speech;
#[cfg(feature = "testkit")]
pub mod testkit;
