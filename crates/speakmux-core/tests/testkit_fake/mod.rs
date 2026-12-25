//! A small provider that speaks HTTP to a replay server, for the kit's tests.
#![allow(dead_code)]

use async_trait::async_trait;
use serde_json::{Value, json};
use speakmux_core::speech::{
    AudioFormat, ErrorKind, ProviderContext, ProviderError, Segment, Speech, SttDetail,
    SttProvider, SttRequest, Transcript, TtsProvider, TtsRequest, Voice, Word,
};
use url::Url;

/// How the fake treats the optional parts of a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Sends everything it is asked for.
    Full,
    /// Sends the request but leaves out the language, the prompt and the speed.
    Forgetful,
    /// Refuses every optional feature, and all of text-to-speech, before
    /// sending anything.
    Limited,
    /// Sends the request and only then says the capability is unsupported.
    LateRefusal,
}

/// A provider with a made-up JSON API under the base URL it is given.
pub struct Fake {
    base: Url,
    context: ProviderContext,
    mode: Mode,
    pcm_sample_rate: u32,
}

impl Fake {
    pub fn new(base: Url, context: ProviderContext, mode: Mode) -> Self {
        Self {
            base,
            context,
            mode,
            pcm_sample_rate: 24_000,
        }
    }

    /// The fake with PCM at `sample_rate` only, as a vendor whose PCM has
    /// another rate than the usual one.
    pub fn with_pcm_at(self, sample_rate: u32) -> Self {
        Self {
            pcm_sample_rate: sample_rate,
            ..self
        }
    }

    async fn send(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<reqwest::Response, ProviderError> {
        let response = request
            .bearer_auth(self.context.credential.expose())
            .send()
            .await
            .map_err(|_| ProviderError::new(ErrorKind::Transport, "the request failed"))?;
        let status = response.status();
        if self.mode == Mode::LateRefusal {
            return Err(unsupported());
        }
        if status.is_success() {
            return Ok(response);
        }
        let kind = match status.as_u16() {
            401 => ErrorKind::Auth,
            400 => ErrorKind::InvalidRequest,
            429 => ErrorKind::Quota,
            _ => ErrorKind::Upstream,
        };
        Err(
            ProviderError::new(kind, format!("HTTP {}", status.as_u16()))
                .with_status(status.as_u16()),
        )
    }

    fn url(&self, path: &str) -> Url {
        self.base.join(path).unwrap()
    }
}

fn unsupported() -> ProviderError {
    ProviderError::new(
        ErrorKind::UnsupportedCapability,
        "the fake does not do that",
    )
}

fn unreadable() -> ProviderError {
    ProviderError::new(ErrorKind::InvalidResponse, "the response could not be read")
}

fn seconds(value: &Value, key: &str) -> f64 {
    value[key].as_f64().unwrap_or(f64::NAN)
}

fn text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_owned()
}

fn items(value: &Value, key: &str) -> Vec<Value> {
    value[key].as_array().cloned().unwrap_or_default()
}

#[async_trait]
impl SttProvider for Fake {
    async fn transcribe(&self, request: SttRequest) -> Result<Transcript, ProviderError> {
        let optional = request.language.is_some()
            || request.prompt.is_some()
            || request.detail != SttDetail::Text;
        if self.mode == Mode::Limited && optional {
            return Err(unsupported());
        }
        let mut body = json!({
            "model": request.model,
            "audio_bytes": request.audio.bytes.len(),
            "detail": format!("{:?}", request.detail),
        });
        if self.mode != Mode::Forgetful {
            if let Some(language) = request.language {
                body["language"] = language.into();
            }
            if let Some(prompt) = request.prompt {
                body["prompt"] = prompt.into();
            }
        }
        let request = self.context.http.post(self.url("stt")).json(&body);
        let answer: Value = self
            .send(request)
            .await?
            .json()
            .await
            .map_err(|_| unreadable())?;
        Ok(Transcript {
            provider_requests: Vec::new(),
            text: text(&answer, "text"),
            language: answer["language"].as_str().map(str::to_owned),
            duration_seconds: answer["duration"].as_f64(),
            segments: items(&answer, "segments")
                .iter()
                .map(|item| Segment {
                    start: seconds(item, "start"),
                    end: seconds(item, "end"),
                    text: text(item, "text"),
                    ..Segment::default()
                })
                .collect(),
            words: items(&answer, "words")
                .iter()
                .map(|item| Word {
                    start: seconds(item, "start"),
                    end: seconds(item, "end"),
                    word: text(item, "word"),
                })
                .collect(),
            confidence: answer["confidence"].as_f64().map(|score| score as f32),
            tokens: None,
        })
    }
}

#[async_trait]
impl TtsProvider for Fake {
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        if self.mode == Mode::Limited {
            return Err(unsupported());
        }
        let pcm = AudioFormat::Pcm16 {
            sample_rate: self.pcm_sample_rate,
        };
        if matches!(request.format, AudioFormat::Pcm16 { .. }) && request.format != pcm {
            return Err(ProviderError::new(
                ErrorKind::UnsupportedFormat,
                "the fake has PCM at one sample rate only",
            ));
        }
        let mut body = json!({
            "model": request.model,
            "input": request.input,
            "voice": request.voice,
            "format": request.format.extension(),
        });
        if let (Some(speed), true) = (request.speed, self.mode != Mode::Forgetful) {
            body["speed"] = speed.into();
        }
        let request = self.context.http.post(self.url("tts")).json(&body);
        let response = self.send(request).await?;
        let mime = response.headers()["content-type"]
            .to_str()
            .unwrap()
            .to_owned();
        let format = [AudioFormat::Wav, AudioFormat::Mp3, AudioFormat::Opus, pcm]
            .into_iter()
            .find(|format| format.mime() == mime)
            .ok_or_else(unreadable)?;
        let audio = response.bytes().await.map_err(|_| unreadable())?;
        Ok(Speech {
            provider_requests: Vec::new(),
            audio,
            format,
            ignored: Vec::new(),
            tokens: None,
        })
    }

    async fn voices(&self, model: &str) -> Result<Vec<Voice>, ProviderError> {
        if self.mode == Mode::Limited {
            return Err(unsupported());
        }
        let request = self
            .context
            .http
            .get(self.url(&format!("voices?model={model}")));
        let answer: Value = self
            .send(request)
            .await?
            .json()
            .await
            .map_err(|_| unreadable())?;
        let voices = answer.as_array().cloned().unwrap_or_default();
        Ok(voices
            .iter()
            .map(|item| Voice {
                id: text(item, "id"),
                name: text(item, "name"),
                languages: Vec::new(),
            })
            .collect())
    }
}
