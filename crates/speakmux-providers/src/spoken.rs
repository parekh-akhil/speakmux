//! Speech that is passed on while its provider makes it, for the adapters
//! whose provider can: the bytes of an answer as they arrive, or the audio
//! in its server-sent events.

use async_trait::async_trait;
use bytes::{BufMut as _, Bytes, BytesMut};
use speakmux_core::speech::{AudioFormat, AudioSource, ErrorKind, ProviderError, Tokens};

use crate::sse::{Event, Events};
use crate::upstream;

#[cfg(test)]
#[path = "spoken_tests.rs"]
mod tests;

/// The status of every answer that is read here.
const OK: u16 = 200;

/// The rate, in Hz, of the raw PCM that [`EventAudio`] makes a WAV file of.
pub(crate) const WAV_RATE: u32 = 24_000;

/// The length of the header [`wav_header`] writes.
const WAV_HEADER: usize = 44;

/// The header of a WAV file of mono, 16-bit samples, `rate` of them to a
/// second, that are `length` bytes. A length that is not known yet, or does
/// not fit, is `0xFFFFFFFF`.
pub(crate) fn wav_header(rate: u32, length: Option<usize>) -> Bytes {
    let known = length.and_then(|length| u32::try_from(length).ok()?.checked_add(36));
    let (file, samples) = known.map_or((u32::MAX, u32::MAX), |file| (file, file - 36));
    let mut header = BytesMut::with_capacity(WAV_HEADER);
    header.extend_from_slice(b"RIFF");
    header.put_u32_le(file);
    header.extend_from_slice(b"WAVEfmt ");
    header.put_u32_le(16);
    header.put_u16_le(1); // integer PCM
    header.put_u16_le(1); // one channel
    header.put_u32_le(rate);
    header.put_u32_le(rate.saturating_mul(2));
    header.put_u16_le(2);
    header.put_u16_le(16);
    header.extend_from_slice(b"data");
    header.put_u32_le(samples);
    header.freeze()
}

/// The error for an answer that has begun and cannot be used. `message` is
/// fixed text.
pub(crate) fn invalid(message: &'static str) -> ProviderError {
    ProviderError::new(ErrorKind::InvalidResponse, message).with_status(OK)
}

/// Refuses `first`, the first audio of an answer to a request for raw PCM,
/// when it starts as a WAV file does: its header would be played as noise. A
/// first piece too short to hold that start is taken as it is.
fn refuse_wav(first: &[u8]) -> Result<(), ProviderError> {
    if first.starts_with(b"RIFF") && first.get(8..12) == Some(b"WAVE".as_slice()) {
        return Err(invalid(
            "the provider's answer to a request for raw PCM is a WAV file",
        ));
    }
    Ok(())
}

/// The body of an answer that is the audio itself.
pub(crate) struct BodyAudio {
    answer: reqwest::Response,
    format: AudioFormat,
    begun: bool,
}

impl BodyAudio {
    /// The audio of `answer`, a success that is not JSON, in `format`.
    pub(crate) fn new(answer: reqwest::Response, format: AudioFormat) -> Self {
        Self {
            answer,
            format,
            begun: false,
        }
    }
}

#[async_trait]
impl AudioSource for BodyAudio {
    async fn next(&mut self) -> Result<Option<Bytes>, ProviderError> {
        let piece = self
            .answer
            .chunk()
            .await
            .map_err(|failure| upstream::from_send(&failure))?;
        if let Some(first) = piece.as_ref().filter(|piece| !piece.is_empty())
            && !std::mem::replace(&mut self.begun, true)
            && matches!(self.format, AudioFormat::Pcm16 { .. })
        {
            refuse_wav(first)?;
        }
        Ok(piece)
    }
}

/// What one event of a speech answer says.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Heard {
    /// The audio in it; empty when there is none.
    pub(crate) audio: Bytes,
    /// Whether the speech is complete with it.
    pub(crate) complete: bool,
}

/// How a provider writes speech into events.
pub(crate) trait EventReader: Send {
    /// Reads one event. An event the reader does not know says nothing.
    ///
    /// # Errors
    ///
    /// The error the event reports, or `InvalidResponse` when it cannot be
    /// read.
    fn read(&mut self, event: &Event) -> Result<Heard, ProviderError>;

    /// The tokens the provider counted, once the speech is complete.
    fn tokens(&self) -> Option<Tokens> {
        None
    }
}

/// The audio in the events of an answer.
///
/// The provider is asked for raw PCM also when the request is for WAV,
/// because none says whether each event of a WAV answer has a header of its
/// own; the header is then written here.
pub(crate) struct EventAudio<R> {
    events: Events,
    reader: R,
    format: AudioFormat,
    begun: bool,
    complete: bool,
}

impl<R: EventReader> EventAudio<R> {
    /// The audio of `answer`, a success that is not JSON, for a request for
    /// `format`; WAV is made of raw PCM at [`WAV_RATE`].
    pub(crate) fn new(answer: reqwest::Response, reader: R, format: AudioFormat) -> Self {
        Self {
            events: Events::new(answer),
            reader,
            format,
            begun: false,
            complete: false,
        }
    }

    /// `audio` as it is given: the first of a WAV answer after its header.
    fn give(&mut self, audio: Bytes) -> Result<Bytes, ProviderError> {
        if std::mem::replace(&mut self.begun, true) {
            return Ok(audio);
        }
        if matches!(self.format, AudioFormat::Wav | AudioFormat::Pcm16 { .. }) {
            refuse_wav(&audio)?;
        }
        if self.format != AudioFormat::Wav {
            return Ok(audio);
        }
        let mut first = BytesMut::with_capacity(WAV_HEADER + audio.len());
        first.extend_from_slice(&wav_header(WAV_RATE, None));
        first.extend_from_slice(&audio);
        Ok(first.freeze())
    }
}

#[async_trait]
impl<R: EventReader> AudioSource for EventAudio<R> {
    async fn next(&mut self) -> Result<Option<Bytes>, ProviderError> {
        while !self.complete {
            let Some(event) = self.events.next().await? else {
                // The connection ended in good order, but the speech did not.
                return Err(ProviderError::new(
                    ErrorKind::Transport,
                    "the provider's answer ended before the speech did",
                ));
            };
            let heard = self.reader.read(&event)?;
            self.complete = heard.complete;
            if !heard.audio.is_empty() {
                return self.give(heard.audio).map(Some);
            }
        }
        if !self.begun {
            return Err(invalid("the provider's speech answer has no audio"));
        }
        Ok(None)
    }

    fn tokens(&self) -> Option<Tokens> {
        self.reader.tokens()
    }
}
