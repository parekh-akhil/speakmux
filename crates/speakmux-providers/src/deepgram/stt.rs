//! Transcription through `POST <base URL>/listen`: the query that carries the
//! options of a request.
//!
//! The parameters are those of
//! <https://developers.deepgram.com/reference/speech-to-text/listen-pre-recorded>.

use async_trait::async_trait;
use reqwest::header::CONTENT_TYPE;
use speakmux_core::speech::{
    AudioFormat, BilledCost, ErrorKind, KeyCheck, LiveRequest, LiveSession, ProviderError, Refusal,
    SttDetail, SttProvider, SttRequest, Transcript,
};
use url::Url;

use super::{Deepgram, transcript};
use crate::key_terms;

#[async_trait]
impl SttProvider for Deepgram {
    /// Checks the key with the list of projects ([`Deepgram::check_key`]).
    async fn check_key(&self) -> Option<Result<KeyCheck, ProviderError>> {
        Some(Deepgram::check_key(self).await)
    }

    /// Transcribes one clip.
    ///
    /// The clip goes up as the raw body, with its format's media type as
    /// `Content-Type`. The query holds `model`, `smart_format=true`, which
    /// adds punctuation and writes figures as digits, then `language` when
    /// the request names one and `detect_language=true` when it does not (an
    /// empty language names none), one
    /// `keyterm` for each key term of the prompt (its parts between commas
    /// and line ends, trimmed, without the empty ones), and `utterances=true`
    /// when the request asks for segments or words.
    ///
    /// The text and the confidence are those of the first alternative of the
    /// first channel; the language is the detected one, else the one sent;
    /// the duration is `metadata.duration`. Segments come from
    /// `results.utterances` and words from the alternative's `words`, each as
    /// its `punctuated_word`, only when the request asks for them. A clip of
    /// silence gives empty text, which is a success. The transcript keeps
    /// the id Deepgram gave the request, `metadata.request_id`, or the
    /// `dg-request-id` header when the body has none.
    ///
    /// # Errors
    ///
    /// Returns an `UnsupportedFormat` error, before anything is sent, for a
    /// clip of raw PCM: Deepgram needs its encoding and rate in the query,
    /// and no live call has checked them. Returns `Auth` when the key is
    /// empty or cannot be sent as a header, `Timeout` or `Transport` when no
    /// answer arrives, the error for the status when Deepgram rejects the
    /// request, and `InvalidResponse` when a successful answer has no
    /// transcript, or, for a request that asked for segments or words, when
    /// its timings cannot be read.
    async fn transcribe(&self, request: SttRequest) -> Result<Transcript, ProviderError> {
        if matches!(request.audio.format, AudioFormat::Pcm16 { .. }) {
            return Err(ProviderError::refused(
                ErrorKind::UnsupportedFormat,
                Refusal::Other(
                    "this provider is not sent clips of raw PCM; send WAV or another container",
                ),
            ));
        }
        let language = request
            .language
            .clone()
            .filter(|language| !language.trim().is_empty());
        let url = listen_url(&self.listen, &request, language.as_deref());
        let post = self
            .context
            .http
            .post(url)
            .header(CONTENT_TYPE, request.audio.format.mime())
            .body(request.audio.bytes);
        let answer = self.send(post).await?;
        let mut transcript =
            transcript::read(answer.status, &answer.body, request.detail, language)?;
        transcript.provider_requests = transcript::request_id(&answer.body)
            .or(answer.request_id)
            .into_iter()
            .collect();
        Ok(transcript)
    }

    /// Opens a live session (`session.rs`).
    async fn live(&self, request: LiveRequest) -> Result<LiveSession, ProviderError> {
        self.open_session(request).await
    }

    fn hears_live(&self) -> bool {
        true
    }

    /// What Deepgram billed for the request it numbered `request`
    /// ([`Deepgram::billed_cost`]).
    async fn billed_cost(&self, request: &str) -> Option<Result<BilledCost, ProviderError>> {
        Some(Deepgram::billed_cost(self, request).await)
    }
}

/// The address of a transcription of `request` in `language`: `listen` with
/// the options of the request added to its query, after any query it already
/// has.
fn listen_url(listen: &Url, request: &SttRequest, language: Option<&str>) -> Url {
    let mut url = listen.clone();
    {
        let mut query = url.query_pairs_mut();
        query
            .append_pair("model", &request.model)
            .append_pair("smart_format", "true");
        match language {
            Some(language) => query.append_pair("language", language),
            None => query.append_pair("detect_language", "true"),
        };
        for term in request
            .prompt
            .as_deref()
            .into_iter()
            .flat_map(key_terms::of)
        {
            query.append_pair("keyterm", term);
        }
        if request.detail != SttDetail::Text {
            query.append_pair("utterances", "true");
        }
    }
    url
}
