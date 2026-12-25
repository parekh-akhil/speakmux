//! The conformance kit's check of `common.outbound_proxy`: a provider that
//! uses the client it is given passes, and one that goes around it does not.
#![cfg(feature = "testkit")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod testkit_fake;

use bytes::Bytes;
use serde_json::json;
use speakmux_core::speech::{AudioFormat, AudioInput, ProviderContext};
use speakmux_core::testkit::{
    PROXIED_HOST, Recording, SttCase, TtsCase, save, speaks_through_proxies, test_context,
    transcribes_through_proxies,
};
use testkit_fake::{Fake, Mode};
use url::Url;

const WAV: &[u8] = b"RIFF\x24\x00\x00\x00WAVEfmt ";

fn recordings() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    let recording = |name: &str, mime: &str, body: Bytes| Recording {
        name: name.to_owned(),
        status: 200,
        headers: vec![("content-type".to_owned(), mime.to_owned())],
        body,
        note: None,
    };
    let text = Bytes::from(json!({ "text": "hello" }).to_string());
    let wav = Bytes::from_static(WAV);
    for recording in [
        recording("stt_sync", "application/json", text),
        recording("tts_synthesis", "audio/wav", wav),
    ] {
        save(folder.path(), &recording, &test_context().credential).unwrap();
    }
    folder
}

fn stt_case() -> SttCase {
    let audio = AudioInput {
        bytes: Bytes::from_static(WAV),
        format: AudioFormat::Wav,
    };
    SttCase::new("model-a", audio, "en")
}

fn tts_case() -> TtsCase {
    TtsCase::new("model-b", "ava", "Hello there.", AudioFormat::Wav)
}

/// A fake that uses the client it is given.
fn follows(base_url: Url, context: ProviderContext) -> Fake {
    Fake::new(base_url, context, Mode::Full)
}

/// A fake with a client of its own, which even finds the server behind the
/// proxy.
fn goes_around(mut base_url: Url, _context: ProviderContext) -> Fake {
    assert_eq!(base_url.host_str(), Some(PROXIED_HOST));
    base_url.set_host(Some("127.0.0.1")).unwrap();
    Fake::new(base_url, test_context(), Mode::Full)
}

#[tokio::test]
async fn a_provider_that_uses_its_client_passes() {
    let folder = recordings();
    transcribes_through_proxies(folder.path(), follows, &stt_case()).await;
    speaks_through_proxies(folder.path(), follows, &tts_case()).await;
}

#[tokio::test]
#[should_panic(expected = "common.outbound_proxy: the proxy was asked for []")]
async fn a_transcription_around_the_proxy_fails() {
    transcribes_through_proxies(recordings().path(), goes_around, &stt_case()).await;
}

#[tokio::test]
#[should_panic(expected = "common.outbound_proxy: the proxy was asked for []")]
async fn a_synthesis_around_the_proxy_fails() {
    speaks_through_proxies(recordings().path(), goes_around, &tts_case()).await;
}
