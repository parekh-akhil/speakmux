//! Speech requests and responses, the provider traits every adapter implements,
//! the single error type adapters return, what a check of a key found, the
//! context an adapter is built from, the constructor for the HTTP client that
//! context holds, the helpers that split long text into pieces, join the
//! pieces' audio, also while it arrives, and read a WAV clip's length, and the finding of a text's
//! language from its script, the tokens a provider counted, what a
//! provider billed for one call, and the transcription of speech while it is
//! spoken, with the change of its rate, and voices made from a recording.

mod audio;
mod billed;
mod context;
mod error;
mod hidden;
mod http;
mod join;
mod key_check;
mod live;
mod resample;
mod script;
mod script_table;
mod split;
mod stitch;
mod stream;
mod stt;
mod stt_stream;
mod tokens;
mod tts;
mod wav;

pub use audio::{AudioFormat, AudioInput};
pub use billed::BilledCost;
pub use context::{Credential, ProviderContext};
pub use error::{ErrorKind, ProviderError, Refusal};
pub use hidden::LengthOnly;
pub use http::{http_client, http_client_from, pass_through_client, provider_client};
pub use join::{can_join, join};
pub use key_check::{KeyCheck, OfferedModel};
pub use live::{LiveEvent, LiveEvents, LiveInput, LiveRequest, LiveSession, Phrase, Turns};
pub use resample::Resampler;
pub use script::detect;
pub use split::split;
pub(crate) use stitch::Stitch;
pub use stream::{AudioSource, SpeechStream};
pub use stt::{Segment, SttDetail, SttProvider, SttRequest, Transcript, Word};
pub use stt_stream::{TranscriptPart, TranscriptSource, TranscriptStream};
pub use tokens::Tokens;
pub use tts::{Cloning, Speech, TtsField, TtsProvider, TtsRequest, Voice};
pub use wav::wav_duration;
#[cfg(feature = "testkit")]
pub(crate) use wav::wav_pcm;
