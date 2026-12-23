//! Synthesis through `POST <base URL>/audio/speech`, and the voice list.

use async_trait::async_trait;
use serde::Serialize;
use speakmux_core::speech::{
    KeyCheck, ProviderError, Speech, TtsField, TtsProvider, TtsRequest, Voice,
};

use super::error::invalid_response;
use super::{Capability, OpenAiCompatible};

/// The JSON body of a speech request.
#[derive(Serialize)]
struct SpeechBody<'a> {
    model: &'a str,
    input: &'a str,
    voice: &'a str,
    response_format: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    speed: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    instructions: Option<&'a str>,
}

#[async_trait]
impl TtsProvider for OpenAiCompatible {
    /// Checks the key with the list of models ([`OpenAiCompatible::check_key`]).
    async fn check_key(&self) -> Option<Result<KeyCheck, ProviderError>> {
        Some(OpenAiCompatible::check_key(self).await)
    }

    /// Synthesizes speech for one request.
    ///
    /// The body is JSON with `model`, `input`, `voice`, `response_format`
    /// (the format's name, `pcm` for 16-bit PCM), `speed` when it is set and
    /// `instructions` when they are set. For a vendor whose options list
    /// [`Capability::Instructions`] as unsupported, instructions are not
    /// sent and the speech lists them as ignored ([`Speech::ignored`]); the
    /// request is not refused for them.
    /// For a vendor whose options list a speed as unsupported, a speed of
    /// exactly 1.0 is left out and the request is sent without the field.
    /// The format has no language field, so the request's `language` is never
    /// sent, and the speech lists it as ignored too. It has no field for a PCM sample rate either: the vendor returns
    /// the one rate in the vendor options. The audio comes back as the body
    /// of the answer, in the format that was asked for.
    ///
    /// # Errors
    ///
    /// Returns an `UnsupportedCapability` error, before anything is sent,
    /// when the vendor options list the output format as unsupported, or
    /// list a speed as unsupported and the request sets one other than 1.0,
    /// and an `UnsupportedFormat` error, also
    /// before anything is sent, when the request asks for PCM at another
    /// sample rate than the vendor returns. Returns `Auth` when the
    /// credential is empty or cannot be sent as a header, `Timeout` or `Transport` when
    /// no answer arrives, the error for the status when the provider rejects
    /// the request, and `InvalidResponse` when a successful answer is JSON or
    /// is empty.
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        let format = self.options.output(request.format)?;
        let speed = self.options.speed(request.speed)?;
        let heeded = self.options.supports(Capability::Instructions);
        let instructions = request.instructions.as_deref();
        let body = SpeechBody {
            model: &request.model,
            input: &request.input,
            voice: &request.voice,
            response_format: format.extension(),
            speed,
            instructions: instructions.filter(|_| heeded),
        };
        let ignored = [
            (TtsField::Instructions, instructions.is_some() && !heeded),
            (TtsField::Language, request.language.is_some()),
        ]
        .into_iter()
        .filter_map(|(field, ignored)| ignored.then_some(field))
        .collect();
        let post = self.context.http.post(self.speech.clone());
        let answer = self.send(post.json(&body)).await?;
        if answer.is_json() {
            return Err(invalid_response(
                answer.status,
                "the provider answered a speech request with JSON, not audio",
            ));
        }
        if answer.body.is_empty() {
            return Err(invalid_response(
                answer.status,
                "the provider answered a speech request with no audio",
            ));
        }
        Ok(Speech {
            provider_requests: Vec::new(),
            audio: answer.body,
            format,
            ignored,
            tokens: None,
        })
    }

    /// Lists the voices the vendor options hold for `model`. No request is
    /// sent: the format has no endpoint for it.
    ///
    /// The list is empty for a model the vendor options hold no voices for:
    /// a model of another kind, a misspelled name, or any model of a server
    /// whose options list no voices at all. The model's name must match
    /// exactly, letter case included.
    ///
    /// # Errors
    ///
    /// Returns an `UnsupportedCapability` error when the vendor options list
    /// the voice list as unsupported. A model without voices is not an error.
    async fn voices(&self, model: &str) -> Result<Vec<Voice>, ProviderError> {
        self.options.require(Capability::Voices)?;
        Ok(self.options.voices.get(model).cloned().unwrap_or_default())
    }
}
