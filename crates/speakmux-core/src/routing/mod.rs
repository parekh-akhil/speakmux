//! Routing a request through a chain of providers.
//!
//! Each behaviour is one part in its own module, behind a small interface,
//! built from its own section of the configuration and tested alone:
//!
//! - [`retry`]: whether a failed target is called again, and after how long.
//! - [`fallback`]: whether a chain moves on to its next target after a
//!   failure, or stops.
//! - [`health`]: which targets failed lately and are skipped while they cool
//!   down.
//! - [`select`]: the order in which the targets of a step are tried.
//!
//! The parts do not use each other. Two modules hold what several of them
//! share: [`time`], the source of the random part of a wait or a choice, and
//! [`target`], the name of a target.

pub mod fallback;
pub mod health;
pub mod retry;
pub mod select;
pub mod target;
pub mod time;
