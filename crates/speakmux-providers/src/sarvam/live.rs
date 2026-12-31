//! Live tests: the checks of the conformance kit, made against Sarvam itself.
//!
//! They are ignored by default and need a key in `SARVAM_API_KEY`:
//!
//! ```sh
//! cargo test -p speakmux-providers --lib sarvam::live -- --ignored --test-threads=1
//! ```
//!
//! Each test sends its requests through a local capture server. With
//! `SPEAKMUX_RECORD=1` the answers are saved as the recordings the
//! conformance tests will replay; any other value, and no value, saves
//! nothing. Before an answer is saved, its request id is replaced with zeros:
//! see [`fit_to_save`]. Every call but the key test is billed to the key's
//! account; the whole run costs about three rupees.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::env;

use speakmux_core::speech::{
    AudioFormat, Credential, ErrorKind, ProviderContext, SttProvider as _, TtsProvider as _,
    http_client,
};
use speakmux_core::testkit::{CaptureServer, SttCase, TtsCase, capture, checks, save};
use url::Url;

use super::scrub::fit_to_save;
use super::tests::{
    OLDER_MODEL, OLDER_SPEECH_MODEL, OLDER_SPEECH_VOICE, SPOKEN_IN_GUJARATI, SPOKEN_IN_HINDI,
    gujarati_case, hindi_case, names_case, recordings, short_case, speech_case,
};
use super::{BASE_URL, Sarvam, provider_at};
use crate::live_stream::speech_comes_in_pieces;

/// The environment variable that holds the Sarvam API key.
const KEY_VARIABLE: &str = "SARVAM_API_KEY";

/// A key Sarvam does not know.
const WRONG_KEY: &str = "speakmux0live0test0key0that0does0not0exist";

/// The adapter behind a capture server, and the key it sends.
struct Live {
    server: CaptureServer,
    credential: Credential,
}

impl Live {
    /// With the key in `SARVAM_API_KEY`.
    ///
    /// # Panics
    ///
    /// Panics when the variable is not set or is empty.
    async fn start() -> Self {
        Self::with_key(key()).await
    }

    async fn with_key(key: String) -> Self {
        Self {
            server: capture(Url::parse(BASE_URL).unwrap()).await,
            credential: Credential::new(key),
        }
    }

    fn context(&self) -> ProviderContext {
        ProviderContext::new(http_client().unwrap(), self.credential.clone())
    }

    fn provider(&self) -> Sarvam {
        provider_at(self.server.url(), self.context())
    }

    /// Saves Sarvam's last answer as the recording `name` in the folder `dir`
    /// of the recordings, when `SPEAKMUX_RECORD` is `1`.
    fn keep(&self, dir: &str, name: &str) {
        if env::var_os("SPEAKMUX_RECORD").is_none_or(|value| value != "1") {
            return;
        }
        let answer = self.server.last_recording(name).unwrap();
        let fit = fit_to_save(answer)
            .unwrap_or_else(|refusal| panic!("{name}: {refusal}, so nothing was saved"));
        save(&recordings().join(dir), &fit, &self.credential).unwrap();
    }
}

fn key() -> String {
    let key = env::var(KEY_VARIABLE).unwrap_or_default();
    assert!(
        !key.trim().is_empty(),
        "{KEY_VARIABLE} is not set: a live test needs a Sarvam API key"
    );
    key
}

/// The three clips and the folder of the recordings of each.
fn clips() -> [(SttCase, &'static str); 3] {
    [
        (short_case(), ""),
        (hindi_case(), "hi"),
        (gujarati_case(), "gu"),
    ]
}

/// The speech case on `bulbul:v3`.
fn older_speech() -> TtsCase {
    TtsCase {
        model: OLDER_SPEECH_MODEL.to_owned(),
        voice: OLDER_SPEECH_VOICE.to_owned(),
        ..speech_case()
    }
}

#[tokio::test]
#[ignore = "calls Sarvam"]
async fn live_stt_sync() {
    let live = Live::start().await;
    checks::stt_sync(&live.provider(), &short_case()).await;
    live.keep("", "stt_sync");
}

#[tokio::test]
#[ignore = "calls Sarvam"]
async fn live_stt_language_hint() {
    let live = Live::start().await;
    for (case, dir) in clips() {
        checks::stt_language_hint(&live.provider(), &case, None).await;
        live.keep(dir, "stt_language_hint");
    }
    let older = SttCase {
        model: OLDER_MODEL.to_owned(),
        ..short_case()
    };
    checks::stt_language_hint(&live.provider(), &older, None).await;
    live.keep("older", "stt_language_hint");
}

#[tokio::test]
#[ignore = "calls Sarvam"]
async fn live_stt_language_detect() {
    let live = Live::start().await;
    for (case, dir) in clips() {
        checks::stt_language_detect(&live.provider(), &case).await;
        live.keep(dir, "stt_language_detect");
    }
}

#[tokio::test]
#[ignore = "calls Sarvam"]
async fn live_stt_prompt() {
    let live = Live::start().await;
    checks::stt_prompt(&live.provider(), &names_case(), None).await;
    live.keep("", "stt_prompt");
}

#[tokio::test]
#[ignore = "calls Sarvam"]
async fn live_stt_word_timestamps() {
    let live = Live::start().await;
    checks::stt_word_timestamps(&live.provider(), &short_case()).await;
    live.keep("", "stt_word_timestamps");
}

#[tokio::test]
#[ignore = "calls Sarvam"]
async fn live_stt_verbose() {
    let live = Live::start().await;
    checks::stt_verbose(&live.provider(), &short_case()).await;
    live.keep("", "stt_verbose");
}

/// Both models, and `bulbul:v4-flash` in Hindi and Gujarati, whose language is
/// found from the script.
#[tokio::test]
#[ignore = "calls Sarvam"]
async fn live_tts_synthesis() {
    let live = Live::start().await;
    let spoken = |text: &str| TtsCase {
        input: text.to_owned(),
        ..speech_case()
    };
    for (case, dir) in [
        (speech_case(), ""),
        (spoken(SPOKEN_IN_HINDI), "hi"),
        (spoken(SPOKEN_IN_GUJARATI), "gu"),
        (older_speech(), "older"),
    ] {
        checks::tts_synthesis(&live.provider(), &case).await;
        live.keep(dir, "tts_synthesis");
    }
}

#[tokio::test]
#[ignore = "calls Sarvam"]
async fn live_tts_formats() {
    let live = Live::start().await;
    let case = speech_case();
    checks::tts_format_wav(&live.provider(), &case).await;
    live.keep("", "tts_format_wav");
    checks::tts_format_pcm(&live.provider(), &case).await;
    live.keep("", "tts_format_pcm");
    checks::tts_format_mp3(&live.provider(), &case).await;
    live.keep("", "tts_format_mp3");
    checks::tts_format_opus(&live.provider(), &case).await;
    live.keep("", "tts_format_opus");
}

#[tokio::test]
#[ignore = "calls Sarvam"]
async fn live_tts_speed() {
    let live = Live::start().await;
    checks::tts_speed(&live.provider(), &speech_case(), None).await;
    live.keep("", "tts_speed");
}

/// Through the capture server for the recording, and a longer text without it,
/// to see the audio come in pieces.
#[tokio::test]
#[ignore = "calls Sarvam"]
async fn live_tts_stream() {
    let live = Live::start().await;
    let case = speech_case();
    checks::tts_stream(&live.provider(), &case).await;
    live.keep("", "tts_stream");
    let direct = super::provider(live.context()).unwrap();
    for format in [AudioFormat::Wav, case.pcm(), AudioFormat::Mp3] {
        speech_comes_in_pieces(&direct, &case, format).await;
    }
}

/// One voice of each language `bulbul:v4-flash` has a voice for: a name Sarvam
/// does not know is answered with 400.
#[tokio::test]
#[ignore = "calls Sarvam"]
async fn live_tts_voices() {
    let live = Live::start().await;
    let provider = live.provider();
    let case = speech_case();
    checks::tts_voices(&provider, &case).await;
    let mut heard = Vec::new();
    for voice in provider.voices(&case.model).await.unwrap() {
        if heard.contains(&voice.languages) {
            continue;
        }
        let by_voice = TtsCase {
            voice: voice.id.clone(),
            ..case.clone()
        };
        let spoken = provider.synthesize(by_voice.request()).await;
        assert!(spoken.is_ok(), "{}: {:?}", voice.id, spoken.err());
        heard.push(voice.languages);
    }
}

#[tokio::test]
#[ignore = "calls Sarvam"]
async fn live_common_error_mapping() {
    let live = Live::start().await;
    let stranger = Live::with_key(WRONG_KEY.to_owned()).await;
    let auth = stranger.provider().transcribe(short_case().request()).await;
    let missing = SttCase {
        model: "speakmux-no-such-model".to_owned(),
        ..short_case()
    };
    let bad_request = live.provider().transcribe(missing.request()).await;
    // The check comes first: an answer that is mapped wrongly is not kept.
    checks::common_error_mapping(&auth, &bad_request);
    stranger.keep("", "error_auth");
    live.keep("", "error_bad_request");
}

/// The key test costs nothing and saves nothing.
#[tokio::test]
#[ignore = "calls Sarvam"]
async fn live_key_check() {
    let live = Live::start().await;
    let stranger = Live::with_key(WRONG_KEY.to_owned()).await;
    let refused = stranger.provider().check_key().await.unwrap_err();
    assert_eq!(refused.kind(), ErrorKind::Auth, "{refused}");
    live.provider().check_key().await.unwrap();
}
