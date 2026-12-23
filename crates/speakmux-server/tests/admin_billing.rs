//! What providers billed: a request of a Deepgram entry is kept with the id
//! Deepgram gave its call, the cost Deepgram billed is read later with the
//! same key, and Activity, Usage, the export and Services show it. And the
//! owner's own prices of `[prices]`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use serde_json::{Value, json};
use server_common::{KEY, KEY_VARIABLE, Running, browser, client, env};
use server_replay::{TRANSCRIPTIONS, form};
use speakmux_core::config::Strategy;
use speakmux_core::routing::chain::Provider;
use speakmux_core::speech::{
    BilledCost, ErrorKind, ProviderError, Speech, SttProvider, SttRequest, Transcript, TtsProvider,
    TtsRequest, Voice,
};
use speakmux_server::admin::Admin;
use speakmux_server::billing::read_bills;
use speakmux_server::{AppState, ConfigFile, app, check};

const PASSWORD: &str = "correct horse battery staple";
const DEEPGRAM_VARIABLE: &str = "ZQ_DEEPGRAM_KEY";
const DEEPGRAM_KEY: &str = "zq-deepgram-key-0123456789";
const CALL: &str = "6f2b8d0e-0000-4000-8000-000000000001";

/// Far enough on that every call is due.
const LATER: u64 = 4_000_000_000;

/// What the fake answers when asked what it billed.
type Bill = Arc<Mutex<Result<BilledCost, ProviderError>>>;

/// A Deepgram that hears 60 seconds of English, numbers its call [`CALL`]
/// and answers what it billed with `bill`, counting the readings.
struct FakeDeepgram {
    bill: Bill,
    readings: Arc<Mutex<Vec<String>>>,
}

#[async_trait]
impl SttProvider for FakeDeepgram {
    async fn transcribe(&self, _request: SttRequest) -> Result<Transcript, ProviderError> {
        Ok(Transcript {
            text: "zq-heard-words".to_owned(),
            language: Some("en".to_owned()),
            duration_seconds: Some(60.0),
            segments: Vec::new(),
            words: Vec::new(),
            confidence: None,
            tokens: None,
            provider_requests: vec![CALL.to_owned()],
        })
    }

    async fn billed_cost(&self, request: &str) -> Option<Result<BilledCost, ProviderError>> {
        self.readings.lock().unwrap().push(request.to_owned());
        Some(self.bill.lock().unwrap().clone())
    }
}

#[async_trait]
impl TtsProvider for FakeDeepgram {
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        Ok(Speech {
            audio: Bytes::from_static(b"spoken"),
            format: request.format,
            ignored: Vec::new(),
            tokens: None,
            provider_requests: Vec::new(),
        })
    }

    async fn voices(&self, _model: &str) -> Result<Vec<Voice>, ProviderError> {
        Ok(Vec::new())
    }
}

/// The configuration of [`Gateway`], with `extra` at its end.
fn configuration(extra: &str) -> String {
    format!(
        "[server]\nlisten = \"127.0.0.1:0\"\nmax_request_bytes = 1048576\n\n\
         [server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n\
         [providers.deepgram]\ncredentials = [\"env:{DEEPGRAM_VARIABLE}\"]\n\n\
         [chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
         [[chains.listen.steps]]\ntargets = [\"deepgram/nova-3\"]\n\n{extra}"
    )
}

/// The state of `text` with `provider` as its `deepgram` entry.
async fn state_of(text: &str, provider: &Provider, admin: Admin) -> AppState {
    let file = ConfigFile {
        text,
        name: "config.toml",
    };
    check(file, &env(&[(DEEPGRAM_VARIABLE, DEEPGRAM_KEY)]))
        .unwrap()
        .with_providers(|providers| {
            providers.with("deepgram", Strategy::Ordered, vec![provider.clone()])
        })
        .with_admin(admin)
        .ready()
        .await
        .unwrap()
}

/// A gateway with a `deepgram` entry served by [`FakeDeepgram`], the chain
/// `listen`, the admin API and `extra`, and a browser signed in to it.
struct Gateway {
    state: AppState,
    provider: Provider,
    server: Running,
    browser: reqwest::Client,
    bill: Bill,
    readings: Arc<Mutex<Vec<String>>>,
    _folder: tempfile::TempDir,
}

impl Gateway {
    async fn start(extra: &str) -> Self {
        let text = configuration(extra);
        let folder = tempfile::tempdir().unwrap();
        let config = folder.path().join("config.toml");
        std::fs::write(&config, &text).unwrap();
        let store = speakmux_store::Store::open(&folder.path().join("speakmux.db")).unwrap();
        let bill: Bill = Arc::new(Mutex::new(Ok(BilledCost::Pending)));
        let readings = Arc::new(Mutex::new(Vec::new()));
        let fake = Arc::new(FakeDeepgram {
            bill: Arc::clone(&bill),
            readings: Arc::clone(&readings),
        });
        let provider = Provider {
            stt: Some(Arc::clone(&fake) as Arc<dyn SttProvider>),
            tts: Some(fake as Arc<dyn TtsProvider>),
        };
        let opened = Admin::open(store, false, Some(config)).unwrap();
        let code = opened.setup_code.clone().unwrap();
        let state = state_of(&text, &provider, opened.admin).await;
        let server = Running::serve(&state, app(state.clone())).await;
        let browser = browser();
        let answer = browser
            .post(server.url("/admin/api/setup"))
            .json(&json!({ "code": code, "password": PASSWORD }))
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status(), 204);
        Self {
            state,
            provider,
            server,
            browser,
            bill,
            readings,
            _folder: folder,
        }
    }

    /// The state the gateway has once `[billing]` is turned off: the same
    /// store and the same Deepgram.
    async fn with_billing_off(&self) -> AppState {
        let text = configuration("[billing]\ndeepgram = false\n");
        let admin = self.state.admin().unwrap().clone();
        state_of(&text, &self.provider, admin).await
    }

    /// Sends a transcription to `listen`, as an app, and waits until the
    /// usage log keeps it.
    async fn transcribe(&self) -> Value {
        let answer = client()
            .post(self.server.url(TRANSCRIPTIONS))
            .header("authorization", format!("Bearer {KEY}"))
            .multipart(form(&[("model", "listen"), ("language", "en")]))
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status(), 200);
        for _ in 0..100 {
            let page = self.read("/activity").await;
            if let Some(item) = page["items"].as_array().unwrap().first() {
                return item.clone();
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the usage log did not keep the request");
    }

    /// Reads `path` of the admin API, and checks that no secret is in it.
    async fn read(&self, path: &str) -> Value {
        serde_json::from_str(&self.read_text(path).await).unwrap()
    }

    async fn read_text(&self, path: &str) -> String {
        let response = self
            .browser
            .get(self.server.url(&format!("/admin/api{path}")))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200, "{path}");
        let text = response.text().await.unwrap();
        for secret in [KEY, DEEPGRAM_KEY, PASSWORD, "zq-heard-words"] {
            assert!(!text.contains(secret), "{path}: {text}");
        }
        text
    }

    /// The request numbered as `item` is, read again.
    async fn again(&self, item: &Value) -> Value {
        let id = item["id"].as_i64().unwrap();
        self.read(&format!("/activity/{id}")).await["request"].clone()
    }

    fn bill(&self, bill: Result<BilledCost, ProviderError>) {
        *self.bill.lock().unwrap() = bill;
    }
}

#[tokio::test]
async fn a_deepgram_request_waits_for_its_bill_then_shows_what_deepgram_billed() {
    let gateway = Gateway::start("").await;
    let item = gateway.transcribe().await;
    assert_eq!(item["billed"], "waiting");
    assert_eq!(item["billed_usd"], Value::Null);
    // 60 seconds at $0.258 an hour.
    let estimate = item["cost_usd"].as_f64().unwrap();
    assert!((estimate - 0.0043).abs() < 1e-9, "{estimate}");
    assert_eq!(item["price_from"], "manifest");

    assert_eq!(
        read_bills(&gateway.state, 0).await.unwrap(),
        0,
        "not due yet"
    );
    gateway.bill(Ok(BilledCost::Usd(0.0039)));
    assert_eq!(read_bills(&gateway.state, LATER).await.unwrap(), 1);

    let read = gateway.again(&item).await;
    assert_eq!(read["billed"], "billed");
    assert_eq!(read["billed_usd"], 0.0039);
    assert_eq!(read["cost_usd"], item["cost_usd"], "the estimate stays");
    assert_eq!(*gateway.readings.lock().unwrap(), [CALL]);
    assert_eq!(read_bills(&gateway.state, LATER).await.unwrap(), 0);

    let usage = gateway.read("/usage").await;
    let total = &usage["total"];
    assert_eq!(total["billed"], 1);
    assert_eq!(total["billed_usd"], 0.0039);
    assert_eq!(
        total["spent_usd"], 0.0039,
        "the bill in place of the estimate"
    );
    assert!((total["cost_usd"].as_f64().unwrap() - 0.0043).abs() < 1e-9);

    let services = gateway.read("/services").await;
    assert_eq!(services[0]["keys"][0]["reads_billing"], true);
}

#[tokio::test]
async fn a_bill_deepgram_has_not_recorded_is_read_again_then_given_up() {
    let gateway = Gateway::start("").await;
    let item = gateway.transcribe().await;

    for round in 0..3 {
        let now = LATER + round * 3_600;
        assert_eq!(read_bills(&gateway.state, now).await.unwrap(), 1, "{round}");
    }

    let read = gateway.again(&item).await;
    assert_eq!(read["billed"], "unknown");
    assert_eq!(read["billed_usd"], Value::Null);
    assert_eq!(gateway.readings.lock().unwrap().len(), 3);
    assert_eq!(read_bills(&gateway.state, LATER * 2).await.unwrap(), 0);
    let total = gateway.read("/usage").await["total"].clone();
    assert_eq!(total["spent_usd"], total["cost_usd"], "the estimate counts");
}

#[tokio::test]
async fn a_key_that_may_not_read_the_bill_gives_up_and_services_says_so() {
    let gateway = Gateway::start("").await;
    let item = gateway.transcribe().await;
    gateway.bill(Err(ProviderError::new(
        ErrorKind::Auth,
        "the key may not read what Deepgram billed",
    )));

    assert_eq!(read_bills(&gateway.state, LATER).await.unwrap(), 1);

    assert_eq!(gateway.again(&item).await["billed"], "unknown");
    let services = gateway.read("/services").await;
    assert_eq!(services[0]["keys"][0]["reads_billing"], false);
}

#[tokio::test]
async fn an_error_that_is_not_the_keys_is_read_again() {
    let gateway = Gateway::start("").await;
    let item = gateway.transcribe().await;
    gateway.bill(Err(ProviderError::new(ErrorKind::Upstream, "down")));
    assert_eq!(read_bills(&gateway.state, LATER).await.unwrap(), 1);
    assert_eq!(gateway.again(&item).await["billed"], "waiting");

    gateway.bill(Ok(BilledCost::Usd(0.004)));
    assert_eq!(read_bills(&gateway.state, LATER + 3_600).await.unwrap(), 1);

    assert_eq!(gateway.again(&item).await["billed_usd"], 0.004);
}

#[tokio::test]
async fn with_billing_off_no_bill_is_read() {
    let gateway = Gateway::start("[billing]\ndeepgram = false\n").await;
    let item = gateway.transcribe().await;

    assert_eq!(item["billed"], Value::Null);
    assert_eq!(read_bills(&gateway.state, LATER).await.unwrap(), 0);
    assert!(gateway.readings.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_bill_still_waited_for_is_not_read_once_billing_is_turned_off() {
    let gateway = Gateway::start("").await;
    let item = gateway.transcribe().await;
    assert_eq!(item["billed"], "waiting");
    gateway.bill(Ok(BilledCost::Usd(0.0039)));
    let off = gateway.with_billing_off().await;

    assert_eq!(read_bills(&off, LATER).await.unwrap(), 1);

    assert!(
        gateway.readings.lock().unwrap().is_empty(),
        "Deepgram asked"
    );
    let read = gateway.again(&item).await;
    assert_eq!(read["billed"], "unknown");
    assert_eq!(read["cost_usd"], item["cost_usd"], "the estimate stays");
    let services = gateway.read("/services").await;
    assert_eq!(services[0]["keys"][0]["reads_billing"], Value::Null);
}

#[tokio::test]
async fn the_export_holds_the_bill() {
    let gateway = Gateway::start("").await;
    gateway.transcribe().await;
    gateway.bill(Ok(BilledCost::Usd(0.0039)));
    read_bills(&gateway.state, LATER).await.unwrap();

    let csv = gateway.read_text("/usage.csv").await;

    let mut lines = csv.lines();
    let header: Vec<&str> = lines.next().unwrap().split(',').collect();
    let row: Vec<&str> = lines.next().unwrap().split(',').collect();
    let cell = |name: &str| row[header.iter().position(|column| *column == name).unwrap()];
    assert_eq!(cell("price_from"), "manifest");
    assert_eq!(cell("billed_usd"), "0.00390000");
    assert_eq!(cell("billed"), "billed");
}

#[tokio::test]
async fn a_price_of_the_settings_replaces_the_shipped_one() {
    let gateway = Gateway::start(
        "[prices.\"deepgram/nova-3\"]\nunit = \"usd_per_audio_hour\"\namount = 0.36\n\
         as_of = \"2026-12-21\"\n",
    )
    .await;

    let item = gateway.transcribe().await;

    // 60 seconds at $0.36 an hour.
    let cost = item["cost_usd"].as_f64().unwrap();
    assert!((cost - 0.006).abs() < 1e-9, "{cost}");
    assert_eq!(item["price_from"], "settings");
    assert_eq!(item["price_as_of"], "2026-12-21");
}
