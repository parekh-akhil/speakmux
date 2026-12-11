//! Speech requests and responses, the provider traits every adapter implements,
//! the single error type adapters return, and the context an adapter is built
//! from.

mod audio;
mod context;
mod error;
mod stt;
mod tts;

pub use audio::{AudioFormat, AudioInput};
pub use context::{Credential, ProviderContext};
pub use error::{ErrorKind, ProviderError};
pub use stt::{Segment, SttDetail, SttProvider, SttRequest, Transcript, Word};
pub use tts::{Speech, TtsProvider, TtsRequest, Voice};
