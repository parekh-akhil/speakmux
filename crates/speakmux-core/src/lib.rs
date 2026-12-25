//! Shared speakmux types: the provider manifest (its types, its parser and its
//! validation rules), the speech types, provider traits and provider error
//! that every adapter implements and returns, the gateway's configuration
//! file, the HTTP clients that calls leave through, and the parts that route
//! a request through a chain of providers.
//!
//! The `testkit` feature adds the `testkit` module, the conformance kit a
//! provider crate tests itself with. It is off by default.

pub mod config;
pub mod manifest;
pub mod outbound;
pub mod routing;
pub mod speech;
#[cfg(feature = "testkit")]
pub mod testkit;
