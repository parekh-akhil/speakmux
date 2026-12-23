//! What the engine opens: a call that ends at its first sound.

use std::collections::VecDeque;
use std::sync::Arc;

use bytes::Bytes;
use tokio::time::Instant;

use crate::routing::call::{Call, Calling, Ready, Request, Synthesize};
use crate::routing::chain::{GatewaySettings, Written};
use crate::routing::limits::{Spoken, spoken};
use crate::routing::select::Timing;
use crate::speech::{
    AudioFormat, AudioSource, ProviderError, SpeechStream, Stitch, TtsField, TtsProvider,
    TtsRequest,
};

/// A request for speech that is sent on as it is made.
pub(in crate::routing) struct Open(pub(in crate::routing) Synthesize);

impl Request<Arc<dyn TtsProvider>, Opened> for Open {
    fn for_target<'r>(
        &'r self,
        target: &Written<Arc<dyn TtsProvider>>,
        settings: &'r GatewaySettings,
    ) -> Result<Ready<'r, Arc<dyn TtsProvider>, Opened>, ProviderError> {
        let voice = self.0.voice_for(target, settings)?;
        let request = &self.0.0;
        let texts = match spoken(&target.limits, request, &settings.chunking)? {
            Spoken::Whole => vec![request.input.as_str()],
            Spoken::InPieces(texts) => texts,
        };
        Ok(Arc::new(Opening {
            request,
            voice,
            texts,
        }))
    }

    fn timing(&self) -> Timing {
        Timing::FirstSound
    }
}

/// What is opened at one target: `texts` in order, in `voice`.
struct Opening<'r> {
    request: &'r TtsRequest,
    voice: &'r str,
    texts: Vec<&'r str>,
}

impl Call<Arc<dyn TtsProvider>, Opened> for Opening<'_> {
    /// Opens the first text and waits for its first sound. The texts after
    /// it are kept with the provider, to be spoken after the commit point.
    fn call<'a>(&self, provider: &'a Arc<dyn TtsProvider>, model: &str) -> Calling<'a, Opened> {
        let speaker = Speaker {
            provider: Arc::clone(provider),
            request: TtsRequest {
                model: model.to_owned(),
                input: String::new(),
                voice: self.voice.to_owned(),
                language: self.request.language.clone(),
                format: self.request.format,
                speed: self.request.speed,
                instructions: self.request.instructions.clone(),
            },
        };
        let mut texts: VecDeque<String> = self.texts.iter().map(|&text| text.to_owned()).collect();
        Box::pin(async move {
            let text = texts.pop_front().unwrap_or_default();
            let mut part = speaker.speak(text).await?;
            let mut stitch = Stitch::new(part.format);
            let first = part.first_sound(&mut stitch).await?;
            Ok(Opened {
                speaker,
                texts,
                stitch,
                part,
                first,
            })
        })
    }
}

/// A provider with everything of a request but its text.
pub(super) struct Speaker {
    provider: Arc<dyn TtsProvider>,
    request: TtsRequest,
}

/// The answer to one call, under way.
pub(super) struct Part {
    pub(super) began: Instant,
    pub(super) format: AudioFormat,
    pub(super) ignored: Vec<TtsField>,
    pub(super) provider_requests: Vec<String>,
    pub(super) as_made: bool,
    pub(super) audio: Box<dyn AudioSource>,
    /// Whether the source has given its end.
    pub(super) over: bool,
}

impl Speaker {
    /// Calls the provider for `text`.
    pub(super) async fn speak(&self, text: String) -> Result<Part, ProviderError> {
        let began = Instant::now();
        let request = TtsRequest {
            input: text,
            ..self.request.clone()
        };
        let SpeechStream {
            format,
            ignored,
            provider_requests,
            as_made,
            audio,
        } = self.provider.stream(request).await?;
        Ok(Part {
            began,
            format,
            ignored,
            provider_requests,
            as_made,
            audio,
            over: false,
        })
    }
}

impl Part {
    /// Waits for the first audio of the answer that can be sent on.
    pub(super) async fn first_sound(
        &mut self,
        stitch: &mut Stitch,
    ) -> Result<Bytes, ProviderError> {
        stitch.begin(self.format)?;
        loop {
            // An answer that ends without a sound is an error of the stitch.
            if let Some(first) = self.next(stitch).await? {
                return Ok(first);
            }
        }
    }

    /// The next audio of the answer that can be sent on; `None` when what
    /// arrived completes none, or at the end, which sets `over`.
    pub(super) async fn next(
        &mut self,
        stitch: &mut Stitch,
    ) -> Result<Option<Bytes>, ProviderError> {
        match self.audio.next().await? {
            Some(bytes) => stitch.push(bytes),
            None => {
                self.over = true;
                stitch.end()
            }
        }
    }
}

/// Speech whose first sound has arrived.
pub(in crate::routing) struct Opened {
    pub(super) speaker: Speaker,
    pub(super) texts: VecDeque<String>,
    pub(super) stitch: Stitch,
    pub(super) part: Part,
    pub(super) first: Bytes,
}
