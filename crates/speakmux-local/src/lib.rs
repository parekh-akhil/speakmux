//! Speech to text and text to speech on this computer, with no provider and
//! no network.
//!
//! The work is done by [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx),
//! a C++ library that is linked into the program with the feature `engine`.
//! [`library`] says whether this build has it. With it, the module `engine`
//! opens a model from its files and runs it: `Recognizer` writes speech down
//! and `Synthesizer` speaks a text. The module `paradee` runs the one model that
//! sherpa-onnx has no way to run, with the ONNX Runtime inside it.
//!
//! [`models`] lists the models speakmux offers, [`shelf`] says which of them
//! are on this computer, and [`downloads`] fetches one when its owner asks.
//! These need no engine.
//!
//! Every call into the library keeps a thread busy until it is done, for
//! seconds at a time. An async caller runs it on a blocking thread.

pub mod clip;
pub mod downloads;
#[cfg(feature = "engine")]
pub mod engine;
mod fetch;
pub mod host;
pub mod models;
#[cfg(any(test, feature = "engine"))]
mod pace;
#[cfg(feature = "engine")]
pub mod paradee;
pub mod shelf;
#[cfg(feature = "testkit")]
pub mod testkit;
mod unpack;
pub mod wire;
#[cfg(feature = "engine")]
pub mod worker;

/// The speech library a build has in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Library {
    /// The version of sherpa-onnx.
    pub sherpa_onnx: &'static str,
    /// The version of ONNX Runtime inside it, which runs the models.
    pub onnx_runtime: &'static str,
}

/// The speech library of this build, as the library itself reports it, or
/// `None` when the build has none.
#[must_use]
pub fn library() -> Option<Library> {
    #[cfg(feature = "engine")]
    let found = Some(Library {
        sherpa_onnx: sherpa_onnx::version(),
        onnx_runtime: sherpa_onnx::onnxruntime_version(),
    });
    #[cfg(not(feature = "engine"))]
    let found = None;
    found
}
