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
//! - [`limits`]: what one model accepts, from its manifest, and whether a
//!   request may be sent to it at all.
//! - [`voices`]: which voice a target is asked for, when the request names a
//!   voice alias.
//! - [`language`]: the language of a request, and which chain runs it: the
//!   one the request named, or the chain its `languages` gives for that
//!   language.
//!
//! The parts do not use each other. Two modules hold what several of them
//! share: [`time`], the source of the random part of a wait or a choice, and
//! [`target`], the name of a target.
//!
//! Two modules put the parts together, and are the only ones that know
//! [`retry`], [`fallback`], [`health`], [`select`], [`limits`] and
//! [`voices`]: [`chain`] builds a [`Chain`](chain::Chain) from a chain of the
//! configuration and the built providers, and [`engine`] takes a request
//! through it. [`stream`] is what the engine opens for speech that is
//! sent on while it is made, and what gives the rest of it, and [`live`]
//! what it opens for speech that is transcribed while it is spoken.
//! [`trace`] holds what a chain reports about a request.
//!
//! Which chain a request goes to is decided before a chain is given it. The
//! caller asks [`language::choose`] for the language of the request and the
//! name of the chain to run, and gives the request, with that language, to
//! that chain. The chain and the engine choose nothing by language, and the
//! caller holds no rule of it.

mod call;
pub mod chain;
pub mod engine;
pub mod fallback;
pub mod health;
pub mod language;
pub mod limits;
pub mod live;
mod loudness;
mod pick;
pub mod retry;
pub mod select;
pub mod stream;
pub mod target;
pub mod time;
pub mod trace;
pub mod voices;
pub mod words;
