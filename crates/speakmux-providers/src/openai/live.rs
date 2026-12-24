//! Live tests: the calls of the conformance tests, made against OpenAI
//! itself.
//!
//! They are ignored by default and need a key in `OPENAI_API_KEY`, of an
//! account with a paid balance: `gpt-transcribe` has no free tier. In
//! PowerShell:
//!
//! ```powershell
//! $env:OPENAI_API_KEY = "<your key>"
//! cargo test -p speakmux-providers --lib openai::live -- --ignored --test-threads=1
//! ```
//!
//! Each test sends its requests through a local capture server. With
//! `SPEAKMUX_RECORD=1` the answers are saved as the recordings the
//! conformance tests replay; any other value, and no value, saves nothing.
//! OpenAI's answers carry no id of the call in their bodies, so nothing is
//! replaced; an answer that holds anything like an id of the account or of a
//! key is not saved and fails the test: see [`fit_to_save`].
//!
//! Live transcription goes through a relay instead, which keeps what OpenAI
//! said and only the length of what it was sent; every id is replaced by
//! zeros.
//!
//! Run them one at a time, as above, and seldom: every call is billed. All
//! of them together transcribe five short clips and two live ones.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::env;
use std::ffi::OsStr;
use std::path::Path;

use speakmux_core::speech::{
    Credential, ErrorKind, ProviderContext, SttDetail, SttProvider, SttRequest, TranscriptPart,
    http_client,
};
use speakmux_core::testkit::{
    CaptureServer, Recording, SttCase, capture, checks, load, save, test_context,
};
use url::Url;

use super::scrub::fit_to_save;
use super::tests::{
    LIVE_MODEL, MODEL, documented_quota, hindi_case, hindi_recordings, names_case, recordings,
    short_case, spoken_case, spoken_hindi_case,
};
use super::{BASE_URL, provider_at};
use crate::live_transcription;
use crate::openai_compatible::OpenAiCompatible;

/// The environment variable that holds the OpenAI API key.
const KEY_VARIABLE: &str = "OPENAI_API_KEY";

/// The environment variable that turns saving on.
const RECORD_VARIABLE: &str = "SPEAKMUX_RECORD";

/// The one value of [`RECORD_VARIABLE`] that turns saving on.
const RECORD_ON: &str = "1";

/// A key OpenAI does not know, for the recording of a rejected key. It does
/// not start with `sk-`, so OpenAI's message about it holds no `sk-` for the
/// check of a recording to refuse.
const WRONG_KEY: &str = "speakmux-live-test-key-that-does-not-exist";

/// A model OpenAI does not have, for the recording of a rejected request.
const MISSING_MODEL: &str = "speakmux-no-such-model";

/// An OpenAI provider whose requests pass through a capture server.
struct Live {
    server: CaptureServer,
    credential: Credential,
}

impl Live {
    /// Starts a capture server in front of OpenAI, for calls made with the
    /// key in `OPENAI_API_KEY`.
    ///
    /// # Panics
    ///
    /// Panics when the variable is not set or is empty.
    async fn start() -> Self {
        Self::with_key(key_from_environment()).await
    }

    async fn with_key(key: impl Into<String>) -> Self {
        Self {
            server: capture(Url::parse(BASE_URL).unwrap()).await,
            credential: Credential::new(key.into()),
        }
    }

    fn provider(&self) -> OpenAiCompatible {
        let context = ProviderContext::new(http_client().unwrap(), self.credential.clone());
        provider_at(self.server.url(), context)
    }

    /// Saves OpenAI's last answer as the recording `name` in `dir`, when
    /// recording is on.
    fn keep(&self, dir: &Path, name: &str) {
        if !recording_is_on() {
            return;
        }
        let answer = self
            .server
            .last_recording(name)
            .expect("the call reached OpenAI");
        save_checked(dir, answer, &self.credential);
    }
}

/// Saves `recording` in `dir` once [`fit_to_save`] has passed it.
///
/// # Panics
///
/// Panics, and saves nothing, when the recording is refused or cannot be
/// written. The message names the recording and the reason, and no part of
/// the answer.
fn save_checked(dir: &Path, recording: Recording, credential: &Credential) {
    let name = recording.name.clone();
    let fit = fit_to_save(recording)
        .unwrap_or_else(|refusal| panic!("{name}: {refusal}, so nothing was saved"));
    save(dir, &fit, credential).unwrap();
}

/// The key in `OPENAI_API_KEY`.
///
/// # Panics
///
/// Panics when the variable is not set or is empty.
fn key_from_environment() -> String {
    let key = env::var(KEY_VARIABLE).unwrap_or_default();
    assert!(
        !key.trim().is_empty(),
        "{KEY_VARIABLE} is not set: a live test needs an OpenAI API key"
    );
    key
}

/// Whether this run saves the answers it gets.
fn recording_is_on() -> bool {
    turns_recording_on(env::var_os(RECORD_VARIABLE).as_deref())
}

/// Whether `value`, what `SPEAKMUX_RECORD` holds, turns saving on. Only `1`
/// does.
fn turns_recording_on(value: Option<&OsStr>) -> bool {
    value == Some(OsStr::new(RECORD_ON))
}

#[tokio::test]
#[ignore = "calls OpenAI"]
async fn live_stt_sync() {
    let live = Live::start().await;
    checks::stt_sync(&live.provider(), &short_case()).await;
    live.keep(&recordings(), "stt_sync");
}

#[tokio::test]
#[ignore = "calls OpenAI"]
async fn live_stt_language_hint() {
    let live = Live::start().await;
    checks::stt_language_hint(&live.provider(), &short_case(), None).await;
    live.keep(&recordings(), "stt_language_hint");

    checks::stt_language_hint(&live.provider(), &hindi_case(), None).await;
    live.keep(&hindi_recordings(), "stt_language_hint");
}

/// A clip sent with no language comes back with the language OpenAI found.
#[tokio::test]
#[ignore = "calls OpenAI"]
async fn live_stt_language_detect() {
    let live = Live::start().await;
    checks::stt_language_detect(&live.provider(), &hindi_case()).await;
    live.keep(&hindi_recordings(), "stt_language_detect");
}

#[tokio::test]
#[ignore = "calls OpenAI"]
async fn live_stt_prompt() {
    let live = Live::start().await;
    checks::stt_prompt(&live.provider(), &names_case(), None).await;
    live.keep(&recordings(), "stt_prompt");
}

/// A session of `case` at the speed of speech, saved in `dir` when recording
/// is on.
async fn transcribed_live(case: &SttCase, dir: &Path) {
    let keep = recording_is_on().then_some(dir);
    let key = key_from_environment();
    live_transcription::transcribe(BASE_URL, provider_at, key, case, true, keep).await;
}

#[tokio::test]
#[ignore = "calls OpenAI"]
async fn live_stt_live() {
    transcribed_live(&spoken_case(), &recordings()).await;
}

#[tokio::test]
#[ignore = "calls OpenAI"]
async fn live_stt_live_hindi() {
    transcribed_live(&spoken_hindi_case(), &hindi_recordings()).await;
}

/// The text of a clip comes in pieces that make up the whole of it. Nothing
/// is saved; when the pieces came is printed, without the words.
#[tokio::test]
#[ignore = "calls OpenAI"]
async fn live_text_as_it_is_found() {
    let live = Live::start().await;
    let context = ProviderContext::new(http_client().unwrap(), live.credential.clone());
    // Not through the capture server, which waits for the whole answer.
    let provider = provider_at(Url::parse(BASE_URL).unwrap(), context);
    let began = std::time::Instant::now();
    let mut stream = provider
        .transcribe_stream(short_case().request())
        .await
        .unwrap();
    assert!(stream.as_made);
    let mut pieces = String::new();
    let whole = loop {
        match stream.source.next().await.unwrap() {
            TranscriptPart::Text(text) => {
                println!(
                    "{} characters after {:?}",
                    text.chars().count(),
                    began.elapsed()
                );
                pieces.push_str(&text);
            }
            TranscriptPart::Complete(transcript) => break transcript,
        }
    };
    println!("complete after {:?}", began.elapsed());
    assert!(!whole.text.trim().is_empty());
    assert_eq!(pieces.trim(), whole.text.trim());
}

/// A request for timings is refused before anything is sent, and nothing
/// reaches OpenAI.
#[tokio::test]
#[ignore = "calls OpenAI"]
async fn live_timings_are_refused_before_sending() {
    let live = Live::start().await;
    for detail in [SttDetail::Segments, SttDetail::Words] {
        let request = SttRequest {
            detail,
            ..short_case().request()
        };
        let refused = live.provider().transcribe(request).await.unwrap_err();
        assert_eq!(refused.kind(), ErrorKind::UnsupportedCapability);
    }
    assert!(live.server.last_recording("none").is_none());
}

#[tokio::test]
#[ignore = "calls OpenAI"]
async fn live_common_error_mapping() {
    // The key is read first: without one this test must make no call and
    // replace no recording.
    let key = key_from_environment();
    let case = short_case();
    let stranger = Live::with_key(WRONG_KEY).await;
    let auth = stranger.provider().transcribe(case.request()).await;

    let live = Live::with_key(key).await;
    let missing = SttCase {
        model: MISSING_MODEL.to_owned(),
        ..case
    };
    let bad_request = live.provider().transcribe(missing.request()).await;

    // The check comes first: an answer that is mapped wrongly is not kept.
    checks::common_error_mapping(&auth, &bad_request);
    stranger.keep(&recordings(), "error_auth");
    live.keep(&recordings(), "error_bad_request");
}

/// Writes the recording `error_quota`. It makes no call: see
/// [`documented_quota`].
#[test]
#[ignore = "writes a recording"]
fn the_documented_quota_answer_is_saved_when_recording() {
    if recording_is_on() {
        save_checked(
            &recordings(),
            documented_quota(),
            &test_context().credential,
        );
    }
}

/// The test of a key lists the models the key may use, among them
/// both models of the manifest. Nothing is saved.
#[tokio::test]
#[ignore = "calls OpenAI"]
async fn live_key_check_lists_models() {
    let live = Live::start().await;
    let check = live.provider().check_key().await.unwrap();
    let models = check.models.expect("OpenAI lists the models of the key");
    let usable = crate::registry::usable_models("openai", &models);
    let ids: Vec<&str> = usable.iter().map(|model| model.id.as_str()).collect();
    assert_eq!(ids, vec![MODEL, LIVE_MODEL]);
}

#[test]
fn only_the_value_1_turns_recording_on() {
    let on = |value: &str| turns_recording_on(Some(OsStr::new(value)));

    assert!(on("1"));
    assert!(!turns_recording_on(None));
    for other in ["", "0", "true", "yes", "on", "11", " 1", "1 "] {
        assert!(!on(other), "`{other}` turned recording on");
    }
}

/// Every recording in the folder, once there are any, is one the live tests
/// would save as it is.
#[test]
fn a_committed_recording_is_fit_to_save_as_it_is() {
    let committed = [
        (recordings(), "stt_sync"),
        (recordings(), "stt_language_hint"),
        (hindi_recordings(), "stt_language_hint"),
        (hindi_recordings(), "stt_language_detect"),
        (recordings(), "stt_prompt"),
        (recordings(), "error_auth"),
        (recordings(), "error_bad_request"),
        (recordings(), "error_quota"),
    ];

    for (dir, name) in committed {
        let Ok(recording) = load(&dir, name) else {
            continue;
        };

        assert_eq!(fit_to_save(recording.clone()), Ok(recording), "{name}");
    }
}

/// The environment variable that holds an OpenAI admin key, for the costs
/// API.
const ADMIN_KEY_VARIABLE: &str = "OPENAI_ADMIN_KEY";

/// Reads the last seven days of costs with the admin key in
/// `OPENAI_ADMIN_KEY`, which costs nothing, and prints each day's speech to
/// text and the line items OpenAI named, so that the filter of
/// [`is_transcription`](super::costs::is_transcription) can be checked
/// against them. Nothing is saved.
#[tokio::test]
#[ignore = "calls OpenAI"]
async fn live_daily_costs_are_read() {
    let key = env::var(ADMIN_KEY_VARIABLE).unwrap_or_default();
    assert!(
        !key.trim().is_empty(),
        "{ADMIN_KEY_VARIABLE} is not set: this test needs an OpenAI admin key"
    );
    let http = http_client().unwrap();
    let base = Url::parse(BASE_URL).unwrap();
    let admin = Credential::new(key.clone());
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let start = now - 6 * 86_400;

    let costs = super::costs::daily_costs(&http, &base, &admin, start, 7, None)
        .await
        .unwrap();
    assert!(!costs.is_empty(), "OpenAI gave no day");
    for cost in &costs {
        println!(
            "day starting {}: ${:.4} of speech to text",
            cost.start, cost.usd
        );
    }

    let mut url = base.clone();
    url.set_path("/v1/organization/costs");
    url.query_pairs_mut()
        .append_pair("start_time", &(start - start % 86_400).to_string())
        .append_pair("bucket_width", "1d")
        .append_pair("limit", "7")
        .append_pair("group_by", "line_item");
    let answer: serde_json::Value = http
        .get(url)
        .bearer_auth(key)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let mut items: Vec<String> = answer["data"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|bucket| bucket["results"].as_array().cloned().unwrap_or_default())
        .filter_map(|result| result["line_item"].as_str().map(str::to_owned))
        .collect();
    items.sort();
    items.dedup();
    println!("line items: {items:?}");
}
