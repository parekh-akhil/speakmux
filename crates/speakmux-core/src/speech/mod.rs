//! Speech requests and responses, the provider traits every adapter implements,
//! the single error type adapters return, the context an adapter is built
//! from, and the constructor for the HTTP client that context holds.

mod audio;
mod context;
mod error;
mod http;
mod stt;
mod tts;

pub use audio::{AudioFormat, AudioInput};
pub use context::{Credential, ProviderContext};
pub use error::{ErrorKind, ProviderError};
pub use http::{http_client, http_client_from};
pub use stt::{Segment, SttDetail, SttProvider, SttRequest, Transcript, Word};
pub use tts::{Speech, TtsProvider, TtsRequest, Voice};
