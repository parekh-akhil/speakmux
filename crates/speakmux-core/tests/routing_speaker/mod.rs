//! A speaker that answers from a script and speaks the text it is sent as
//! WAV, with helpers to build providers over such speakers. Shared by the
//! tests of text spoken in pieces.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Each test file uses its own part of these helpers.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bytes::Bytes;
use speakmux_core::config::{ChainKind, Strategy};
use speakmux_core::routing::chain::{ModelInfo, Provider, Providers};
use speakmux_core::routing::limits::Limits;
use speakmux_core::speech::{AudioFormat, ProviderError, Speech, TtsProvider, TtsRequest, Voice};

use crate::routing_fake::Answer;

/// A speaker that answers each call with the next item of its script and
/// speaks the text it was sent as WAV: each byte of the text twice, as one
/// 16-bit sample, at `rate`.
pub struct Speaker {
    rate: u32,
    script: Mutex<VecDeque<Answer>>,
    heard: Mutex<Vec<TtsRequest>>,
}

impl Speaker {
    pub fn new(script: impl IntoIterator<Item = Answer>) -> Arc<Self> {
        Self::at(8_000, script)
    }

    pub fn at(rate: u32, script: impl IntoIterator<Item = Answer>) -> Arc<Self> {
        Arc::new(Self {
            rate,
            script: Mutex::new(script.into_iter().collect()),
            heard: Mutex::new(Vec::new()),
        })
    }

    /// The text of every call, in order.
    pub fn heard(&self) -> Vec<String> {
        self.each(|request| request.input.clone())
    }

    /// The voice of every call, in order.
    pub fn voices_asked(&self) -> Vec<String> {
        self.each(|request| request.voice.clone())
    }

    fn each(&self, of: impl Fn(&TtsRequest) -> String) -> Vec<String> {
        self.heard.lock().unwrap().iter().map(of).collect()
    }
}

#[async_trait]
impl TtsProvider for Speaker {
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        self.heard.lock().unwrap().push(request.clone());
        let next = self.script.lock().unwrap().pop_front();
        let (delay, result) = next.expect("the script has an answer left");
        tokio::time::sleep(delay).await;
        result?;
        Ok(Speech {
            provider_requests: Vec::new(),
            audio: Bytes::from(wav(self.rate, &samples(&request.input))),
            format: request.format,
            ignored: Vec::new(),
            tokens: None,
        })
    }

    async fn voices(&self, _model: &str) -> Result<Vec<Voice>, ProviderError> {
        Ok(Vec::new())
    }
}

/// The samples a speaker gives for `text`.
pub fn samples(text: &str) -> Vec<u8> {
    text.bytes().flat_map(|byte| [byte, byte]).collect()
}

/// Mono 16-bit WAV with the canonical 44-byte header.
pub fn wav(rate: u32, samples: &[u8]) -> Vec<u8> {
    let length = u32::try_from(samples.len()).unwrap();
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + length).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2_u16.to_le_bytes());
    out.extend_from_slice(&16_u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&length.to_le_bytes());
    out.extend_from_slice(samples);
    out
}

pub fn speaking(speaker: &Arc<Speaker>) -> Provider {
    Provider {
        stt: None,
        tts: Some(Arc::clone(speaker) as Arc<dyn TtsProvider>),
    }
}

/// Entries named as given, each with one speaker, the first with
/// `max_chars` on its model `v`.
pub fn built(entries: &[(&str, &Arc<Speaker>)], max_chars: u32) -> Providers {
    let limited = ModelInfo {
        id: "v".to_owned(),
        kind: ChainKind::Tts,
        limits: Limits {
            max_chars: Some(max_chars),
            ..Limits::default()
        },
    };
    let providers = entries
        .iter()
        .fold(Providers::new(), |providers, (name, speaker)| {
            providers.with(name, Strategy::Ordered, vec![speaking(speaker)])
        });
    providers.with_model(entries[0].0, limited)
}

pub fn request(text: &str) -> TtsRequest {
    TtsRequest {
        model: "the-model-of-the-request".to_owned(),
        input: text.to_owned(),
        voice: "a-voice".to_owned(),
        language: None,
        format: AudioFormat::Wav,
        speed: None,
        instructions: None,
    }
}
