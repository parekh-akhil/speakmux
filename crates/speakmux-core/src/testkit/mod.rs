//! Test support for provider crates, behind the `testkit` feature.
//!
//! A provider proves its capabilities offline by replaying recorded responses:
//!
//! - a [`Recording`] is one recorded response, kept on disk by [`save`] and
//!   read back by [`load`];
//! - [`replay`] starts a local server that answers every request with a
//!   recording and remembers the last request it saw;
//! - [`capture`] starts a local server that passes a live test's requests on
//!   to the real provider and keeps the answer as a recording;
//! - a [`ChunkServer`] answers in timed pieces and can break off, for an
//!   adapter that streams;
//! - a [`ProxyServer`] is an outbound proxy that notes what goes through it;
//! - a [`ScriptedSpeech`] is a provider that does the same without a server,
//!   for what uses providers;
//! - a [`SocketServer`] plays a provider's side of a live session, and a
//!   [`ScriptedLive`] is a provider with live sessions without a server;
//! - a [`Relay`] passes the session of a live test on to the real provider and
//!   keeps what it said as [`Frame`]s, which [`replay_session`] plays again;
//! - [`checks`] holds one function per capability that panics when the
//!   capability's contract is broken, and [`unsupported`] holds the checks for
//!   capabilities a provider refuses;
//! - [`provider_conformance!`](crate::provider_conformance) generates the
//!   tests `cap_<section>_<key>` and `unsupported_<section>_<key>` that
//!   `cargo xtask check-manifests` looks for.
//!
//! Everything here is meant to be called from tests. A broken contract, a
//! recording that cannot be read or a server that cannot start is reported by
//! panicking, as an assertion is.

// The kit is test support: it reports a failure by panicking, like `assert!`.
// The lints that keep panics out of the library are lifted for this module
// only.
#![allow(clippy::expect_used, clippy::panic)]

mod capture;
mod case;
pub mod checks;
mod checks_live;
mod chunks;
mod fields;
mod frames;
mod harness;
mod live;
mod macros;
mod proxy;
mod recording;
mod relay;
mod replay;
mod script;
mod socket;
pub mod unsupported;

pub use capture::{CaptureServer, capture};
pub use case::{DEFAULT_PCM_SAMPLE_RATE, DEFAULT_PROMPT, DEFAULT_SPEED, SttCase, TtsCase};
pub use chunks::{Chunk, ChunkServer};
pub use frames::{Frame, load_frames, replay_session, save_frames};
pub use harness::{
    replay_from, replay_if_recorded, replayed_synthesize, replayed_transcribe, run, test_context,
};
pub use live::{Cue, ScriptedLive, Sent};
pub use proxy::{
    PROXIED_HOST, ProxyScheme, ProxyServer, proxied, speaks_through_proxies,
    transcribes_through_proxies,
};
pub use recording::{Recording, load, save};
pub use relay::Relay;
pub use replay::{ReplayServer, SeenRequest, replay, silent};
pub use script::{Beat, ScriptedSpeech};
pub use socket::{Act, SocketSeen, SocketServer};
