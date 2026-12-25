//! Transcripts that are sent on while they are found, through a chain: the
//! commit point, breaks, and what health hears of them. The clock is paused,
//! so every time is exact.
#![cfg(feature = "testkit")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use routing_fake::{chain_config, effective, id, ms, ordered, outcomes};
use speakmux_core::config::{ChainKind, Strategy};
use speakmux_core::routing::chain::{Chain, GatewaySettings, ModelInfo, Provider, Providers};
use speakmux_core::routing::health::State;
use speakmux_core::routing::limits::Limits;
use speakmux_core::routing::time::FixedJitter;
use speakmux_core::routing::trace::{ChainError, Routed};
use speakmux_core::routing::words::StreamedTranscript;
use speakmux_core::speech::{
    AudioFormat, AudioInput, ErrorKind, ProviderError, SttDetail, SttProvider, SttRequest,
    Transcript, TranscriptPart, TranscriptSource, TranscriptStream,
};
use tokio::time::Instant;

/// What a provider does, one after the other.
#[derive(Clone)]
enum Does {
    Says(&'static str),
    Ends(&'static str),
    Waits(u64),
    Fails(ErrorKind),
}

fn whole(text: &str) -> Transcript {
    Transcript {
        text: text.to_owned(),
        language: None,
        duration_seconds: Some(2.0),
        segments: Vec::new(),
        words: Vec::new(),
        confidence: None,
        tokens: None,
        provider_requests: Vec::new(),
    }
}

/// A provider that sends the text while it finds it.
struct Quick(Mutex<VecDeque<Vec<Does>>>);

impl Quick {
    fn answering(calls: impl IntoIterator<Item = Vec<Does>>) -> Arc<dyn SttProvider> {
        Arc::new(Self(Mutex::new(calls.into_iter().collect())))
    }
}

#[async_trait]
impl SttProvider for Quick {
    async fn transcribe(&self, _request: SttRequest) -> Result<Transcript, ProviderError> {
        panic!("the text is asked for as it is found");
    }

    async fn transcribe_stream(
        &self,
        request: SttRequest,
    ) -> Result<TranscriptStream, ProviderError> {
        assert_eq!(request.model, "v");
        let does = self.0.lock().unwrap().pop_front().expect("one more call");
        Ok(TranscriptStream {
            as_made: true,
            source: Box::new(Source(does.into())),
        })
    }
}

struct Source(VecDeque<Does>);

#[async_trait]
impl TranscriptSource for Source {
    async fn next(&mut self) -> Result<TranscriptPart, ProviderError> {
        loop {
            match self.0.pop_front().expect("nothing is asked after the end") {
                Does::Says(text) => return Ok(TranscriptPart::Text(text.to_owned())),
                Does::Ends(text) => return Ok(TranscriptPart::Complete(whole(text))),
                Does::Waits(millis) => tokio::time::sleep(Duration::from_millis(millis)).await,
                Does::Fails(kind) => return Err(ProviderError::new(kind, "scripted")),
            }
        }
    }
}

/// A provider that answers with the whole text.
struct Whole(&'static str);

#[async_trait]
impl SttProvider for Whole {
    async fn transcribe(&self, _request: SttRequest) -> Result<Transcript, ProviderError> {
        Ok(whole(self.0))
    }
}

/// The chain `a/v`, then `b/v`.
fn chain(served: Vec<Arc<dyn SttProvider>>) -> Chain {
    let mut providers = Providers::new();
    let names = ["a/v", "b/v"];
    let targets = &names[..served.len()];
    for (name, stt) in ["a", "b"].into_iter().zip(served) {
        let provider = Provider {
            stt: Some(stt),
            tts: None,
        };
        let model = ModelInfo {
            id: "v".to_owned(),
            kind: ChainKind::Stt,
            limits: Limits::default(),
        };
        providers = providers
            .with(name, Strategy::Ordered, vec![provider])
            .with_model(name, model);
    }
    let config = chain_config(ChainKind::Stt, 60_000, vec![ordered(targets)]);
    let settings = GatewaySettings::default();
    Chain::new("listen", &config, &effective(), &providers, settings.into()).unwrap()
}

async fn open(chain: &Chain) -> Result<Routed<StreamedTranscript>, ChainError> {
    let request = SttRequest {
        model: "the-model-of-the-request".to_owned(),
        audio: AudioInput {
            bytes: Bytes::from_static(b"clip"),
            format: AudioFormat::Mp3,
        },
        language: None,
        prompt: None,
        detail: SttDetail::Text,
    };
    chain.transcribe_stream(request, &FixedJitter(1.0)).await
}

/// Every text until the end, and the kind of the error that broke it.
async fn rest(words: &mut StreamedTranscript) -> (Vec<String>, Option<ErrorKind>) {
    let mut texts = Vec::new();
    loop {
        match words.next().await {
            Ok(Some(text)) => texts.push(text),
            Ok(None) => return (texts, None),
            Err(error) => return (texts, Some(error.kind())),
        }
    }
}

fn cooling(chain: &Chain) -> bool {
    let state = chain.state(&id("a", 0, "v"), Instant::now());
    matches!(state, State::CoolingDown { .. })
}

#[tokio::test(start_paused = true)]
async fn the_text_is_given_as_it_is_found() {
    let chain = chain(vec![Quick::answering([vec![
        Does::Waits(300),
        Does::Says(""),
        Does::Says("It will"),
        Does::Waits(200),
        Does::Says(" reign"),
        Does::Ends("It will rain."),
    ]])]);

    let mut routed = open(&chain).await.unwrap();

    assert_eq!(routed.latency, ms(300), "to the first words");
    assert!(routed.value.as_made());
    assert!(routed.value.transcript().is_none());
    let said = rest(&mut routed.value).await;
    assert_eq!(
        said,
        (vec!["It will".to_owned(), " reign".to_owned()], None)
    );
    assert_eq!(routed.value.transcript().unwrap().text, "It will rain.");
    assert_eq!(routed.value.next().await.unwrap(), None);
}

#[tokio::test(start_paused = true)]
async fn a_provider_that_answers_whole_gives_one_piece() {
    let chain = chain(vec![Arc::new(Whole("hello"))]);

    let mut routed = open(&chain).await.unwrap();

    assert!(!routed.value.as_made());
    assert_eq!(
        rest(&mut routed.value).await,
        (vec!["hello".to_owned()], None)
    );
    assert_eq!(routed.value.transcript().unwrap(), &whole("hello"));
}

#[tokio::test(start_paused = true)]
async fn silence_is_a_transcript_without_words() {
    for silent in [
        Arc::new(Whole("")) as Arc<dyn SttProvider>,
        Quick::answering([vec![Does::Ends("")]]),
    ] {
        let chain = chain(vec![silent]);
        let mut routed = open(&chain).await.unwrap();
        assert_eq!(rest(&mut routed.value).await, (Vec::new(), None));
        assert_eq!(routed.value.transcript().unwrap().text, "");
    }
}

#[tokio::test(start_paused = true)]
async fn a_failure_before_the_first_words_falls_back() {
    let broken = Quick::answering([vec![Does::Fails(ErrorKind::Auth)]]);
    let chain = chain(vec![broken, Arc::new(Whole("hello"))]);

    let mut routed = open(&chain).await.unwrap();

    assert_eq!(routed.target.to_string(), "b/v");
    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("a/v".to_owned(), "provider_auth"),
            ("b/v".to_owned(), "ok")
        ]
    );
    assert_eq!(rest(&mut routed.value).await.0, ["hello"]);
}

#[tokio::test(start_paused = true)]
async fn a_break_after_the_first_words_ends_the_transcript() {
    let breaks = vec![Does::Says("It"), Does::Fails(ErrorKind::Quota)];
    let chain = chain(vec![
        Quick::answering([breaks]),
        Arc::new(Whole("other words")),
    ]);

    let mut routed = open(&chain).await.unwrap();
    let said = rest(&mut routed.value).await;

    assert_eq!(said, (vec!["It".to_owned()], Some(ErrorKind::Quota)));
    assert!(routed.value.transcript().is_none());
    assert_eq!(routed.value.broke().unwrap().target.to_string(), "a/v");
    assert_eq!(routed.value.next().await.unwrap(), None);
    drop(routed);
    assert!(cooling(&chain));
}

#[tokio::test(start_paused = true)]
async fn a_provider_that_goes_silent_is_given_up() {
    let silent = vec![Does::Says("It"), Does::Waits(600_000)];
    let chain = chain(vec![Quick::answering([silent])]);
    let mut routed = open(&chain).await.unwrap();
    let began = Instant::now();

    let said = rest(&mut routed.value).await;

    assert_eq!(said, (vec!["It".to_owned()], Some(ErrorKind::Timeout)));
    let idle = GatewaySettings::default().streaming.idle_timeout();
    assert_eq!(began.elapsed(), idle);
}

#[tokio::test(start_paused = true)]
async fn a_reader_that_leaves_says_nothing_against_the_provider() {
    let chain = chain(vec![Quick::answering([vec![
        Does::Says("It"),
        Does::Says(" will"),
    ]])]);
    let routed = open(&chain).await.unwrap();

    drop(routed);

    assert!(!cooling(&chain));
}
