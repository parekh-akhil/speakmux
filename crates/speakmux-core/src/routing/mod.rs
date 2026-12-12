//! Routing a request through a chain of providers.
//!
//! Each behaviour is one part in its own module, behind a small interface,
//! built from its own section of the configuration and tested alone:
//!
//! - [`retry`]: whether a failed target is called again, and after how long.
//! - [`fallback`]: whether a chain moves on to its next target after a
//!   failure, or stops.
//!
//! The parts do not use each other. [`time`] holds what several of them
//! share: the source of the random part of a wait or a choice.

pub mod fallback;
pub mod retry;
pub mod time;
