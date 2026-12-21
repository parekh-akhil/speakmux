//! A provider that answers from a script, and helpers to build a chain over
//! such providers. Shared by the tests of the chain engine.
//!
//! Every delay is a `tokio::time::sleep`, so under paused time a test runs at
//! once and every time it reads is exact.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Each test file uses its own part of these helpers.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use speakmux_core::config::{
    ChainConfig, ChainKind, Effective, FallbackConfig, FallbackOverride, HealthConfig,
    HealthOverride, LatencyConfig, LatencyOverride, RetryConfig, RetryOverride, StepConfig,
    Strategy, TargetRef,
};
use speakmux_core::routing::chain::{Chain, Provider, Providers};
use speakmux_core::routing::target::TargetId;
use speakmux_core::routing::time::{FixedJitter, Jitter};
use speakmux_core::routing::trace::Attempt;
use speakmux_core::speech::{
    AudioFormat, AudioInput, ErrorKind, ProviderError, Speech, SttDetail, SttProvider, SttRequest,
    Transcript, TtsProvider, TtsRequest, Voice,
};
use tokio::time::Instant;

/// Text a provider might put in its error. No message of the engine may
/// repeat any of it.
pub const RAW: &str = "raw upstream text sk-live-0123 https://api.example.test/v1?key=0123";

/// The whole of a computed wait, and never an exploring request.
pub const FULL: FixedJitter = FixedJitter(1.0);

/// A jitter that always gives the same fraction and counts how often it is
/// asked.
pub struct Counting {
    fraction: f64,
    asked: AtomicUsize,
}

impl Counting {
    pub fn new(fraction: f64) -> Self {
        Self {
            fraction,
            asked: AtomicUsize::new(0),
        }
    }

    /// How many fractions were asked for so far.
    pub fn asked(&self) -> usize {
        self.asked.load(Ordering::Relaxed)
    }
}

impl Jitter for Counting {
    fn fraction(&self) -> f64 {
        self.asked.fetch_add(1, Ordering::Relaxed);
        self.fraction
    }
}

/// One answer of a script: how long the call takes and how it ends.
pub type Answer = (Duration, Result<(), ProviderError>);

/// One call a fake provider received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    /// The model the request asked for.
    pub model: String,
    /// The time on the paused clock when the call started.
    pub at: Instant,
}

/// A provider for both sides that answers each call with the next item of
/// its script and remembers the calls it got. A call past the end of the
/// script fails the test.
pub struct Fake {
    label: String,
    script: Mutex<VecDeque<Answer>>,
    seen: Mutex<Vec<Seen>>,
}

impl Fake {
    pub fn new(label: &str, script: impl IntoIterator<Item = Answer>) -> Arc<Self> {
        Arc::new(Self {
            label: label.to_owned(),
            script: Mutex::new(script.into_iter().collect()),
            seen: Mutex::new(Vec::new()),
        })
    }

    /// Every call so far, in order.
    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }

    /// How many calls the provider got.
    pub fn calls(&self) -> usize {
        self.seen.lock().unwrap().len()
    }

    /// When each call started, as time since `start`.
    pub fn times(&self, start: Instant) -> Vec<Duration> {
        self.seen().iter().map(|call| call.at - start).collect()
    }

    async fn answer(&self, model: &str) -> Result<(), ProviderError> {
        self.seen.lock().unwrap().push(Seen {
            model: model.to_owned(),
            at: Instant::now(),
        });
        let next = self.script.lock().unwrap().pop_front();
        let Some((delay, result)) = next else {
            panic!("the script of `{}` has no answer left", self.label);
        };
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        result
    }
}

#[async_trait]
impl SttProvider for Fake {
    async fn transcribe(&self, request: SttRequest) -> Result<Transcript, ProviderError> {
        self.answer(&request.model).await?;
        Ok(Transcript {
            provider_requests: Vec::new(),
            text: self.label.clone(),
            language: None,
            duration_seconds: None,
            segments: Vec::new(),
            words: Vec::new(),
            confidence: None,
            tokens: None,
        })
    }
}

#[async_trait]
impl TtsProvider for Fake {
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        self.answer(&request.model).await?;
        Ok(Speech {
            provider_requests: Vec::new(),
            audio: Bytes::from(self.label.clone()),
            format: request.format,
            ignored: Vec::new(),
            tokens: None,
        })
    }

    async fn voices(&self, _model: &str) -> Result<Vec<Voice>, ProviderError> {
        Ok(Vec::new())
    }
}

pub fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

/// An answer at once.
pub fn ok() -> Answer {
    (Duration::ZERO, Ok(()))
}

/// An answer after `millis`.
pub fn ok_after(millis: u64) -> Answer {
    (ms(millis), Ok(()))
}

/// An error of `kind` at once, with a message the engine must not repeat.
pub fn fail(kind: ErrorKind) -> Answer {
    (Duration::ZERO, Err(error(kind)))
}

/// An error of `kind` after `millis`.
pub fn fail_after(millis: u64, kind: ErrorKind) -> Answer {
    (ms(millis), Err(error(kind)))
}

/// `error` at once.
pub fn fail_with(error: ProviderError) -> Answer {
    (Duration::ZERO, Err(error))
}

pub fn error(kind: ErrorKind) -> ProviderError {
    ProviderError::new(kind, RAW)
}

/// A built provider with both sides served by `fake`.
pub fn both(fake: &Arc<Fake>) -> Provider {
    Provider {
        stt: Some(Arc::clone(fake) as Arc<dyn SttProvider>),
        tts: Some(Arc::clone(fake) as Arc<dyn TtsProvider>),
    }
}

/// Provider entries with strategy `ordered`, each with the given fakes as
/// its credentials.
pub fn providers(entries: &[(&str, &[&Arc<Fake>])]) -> Providers {
    entries
        .iter()
        .fold(Providers::new(), |providers, (name, fakes)| {
            let built = fakes.iter().map(|fake| both(fake)).collect();
            providers.with(name, Strategy::Ordered, built)
        })
}

pub fn id(provider: &str, credential: usize, model: &str) -> TargetId {
    TargetId {
        provider: provider.to_owned(),
        credential,
        model: model.to_owned(),
    }
}

/// A step over `targets`, each written `provider/model`.
pub fn step(targets: &[&str], strategy: Strategy, deadline_ms: Option<u64>) -> StepConfig {
    StepConfig {
        targets: targets
            .iter()
            .map(|written| TargetRef::parse(written).unwrap())
            .collect(),
        strategy,
        deadline_ms,
    }
}

/// An ordered step without a deadline of its own.
pub fn ordered(targets: &[&str]) -> StepConfig {
    step(targets, Strategy::Ordered, None)
}

pub fn chain_config(kind: ChainKind, deadline_ms: u64, steps: Vec<StepConfig>) -> ChainConfig {
    ChainConfig {
        kind,
        display_name: None,
        deadline_ms,
        steps,
        retry: RetryOverride::default(),
        fallback: FallbackOverride::default(),
        health: HealthOverride::default(),
        latency: LatencyOverride::default(),
        default_voice: None,
        default_language: None,
        languages: Default::default(),
    }
}

/// Every part on, with values that differ from the defaults: two calls for
/// a target with a wait of 100 ms, cooldowns of 40 s for quota, 500 s for a
/// rejected key and 10 s after 3 failures in a row.
pub fn effective() -> Effective {
    Effective {
        retry: RetryConfig {
            enabled: true,
            max_attempts: 2,
            base_delay_ms: 100,
            max_delay_ms: 1_000,
            honor_retry_after: true,
        },
        fallback: FallbackConfig {
            enabled: true,
            on_auth: true,
            on_quota: true,
            on_too_large: true,
            on_unsupported: true,
            on_provider_error: true,
        },
        health: HealthConfig {
            enabled: true,
            quota_cooldown_ms: 40_000,
            auth_cooldown_ms: 500_000,
            failure_threshold: 3,
            failure_cooldown_ms: 10_000,
            max_cooldown_ms: 35_000,
        },
        latency: LatencyConfig {
            weight: 1.0,
            explore_one_in: 10,
        },
    }
}

/// `effective` with the three parts that have a switch turned off.
pub fn all_off() -> Effective {
    let on = effective();
    Effective {
        retry: RetryConfig {
            enabled: false,
            ..on.retry
        },
        fallback: FallbackConfig {
            enabled: false,
            ..on.fallback
        },
        health: HealthConfig {
            enabled: false,
            ..on.health
        },
        latency: on.latency,
    }
}

/// A speech-to-text chain named `test` with a deadline of 60 s.
pub fn stt_chain(steps: Vec<StepConfig>, effective: &Effective, providers: &Providers) -> Chain {
    let config = chain_config(ChainKind::Stt, 60_000, steps);
    Chain::new("test", &config, effective, providers, Arc::default()).unwrap()
}

pub fn stt_request() -> SttRequest {
    SttRequest {
        model: "the-model-of-the-request".to_owned(),
        audio: AudioInput {
            bytes: Bytes::from_static(b"RIFF"),
            format: AudioFormat::Wav,
        },
        language: None,
        prompt: None,
        detail: SttDetail::Text,
    }
}

pub fn tts_request() -> TtsRequest {
    TtsRequest {
        model: "the-model-of-the-request".to_owned(),
        input: "Hello there.".to_owned(),
        voice: "a-voice".to_owned(),
        language: None,
        format: AudioFormat::Wav,
        speed: None,
        instructions: None,
    }
}

/// The trace as pairs of the printed target and the code of its outcome,
/// `ok` for a success.
pub fn outcomes(attempts: &[Attempt]) -> Vec<(String, &'static str)> {
    attempts
        .iter()
        .map(|attempt| {
            (
                attempt.target.to_string(),
                attempt.outcome.err().unwrap_or("ok"),
            )
        })
        .collect()
}
