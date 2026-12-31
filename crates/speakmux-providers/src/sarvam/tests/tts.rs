//! Speech: the body the adapter sends, what it refuses before sending, how it
//! reads the audio that comes back, whole and streamed, and the voices.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use speakmux_core::speech::{
    AudioFormat, ErrorKind, ProviderError, Speech, TtsField, TtsProvider, TtsRequest,
};
use speakmux_core::testkit::{replay, silent};

use super::super::voices::{BULBUL_3, BULBUL_4, LANGUAGES, of};
use super::{
    OLDER_SPEECH_MODEL, OLDER_SPEECH_VOICE, SPEECH_MODEL, SPEECH_VOICE, SPOKEN_IN_GUJARATI,
    SPOKEN_IN_HINDI, answer, json_answer, provider, speech_case,
};

/// A WAV file of two samples.
const WAV: &[u8] = b"RIFF\x28\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\xc0\x5d\x00\x00\x80\xbb\x00\x00\x02\x00\x10\x00data\x04\x00\x00\x00\x01\x00\x02\x00";

const PCM: AudioFormat = AudioFormat::Pcm16 {
    sample_rate: 48_000,
};

fn request() -> TtsRequest {
    TtsRequest {
        language: None,
        ..speech_case().request()
    }
}

/// `request` in `format`.
fn in_format(format: AudioFormat) -> TtsRequest {
    TtsRequest {
        format,
        ..request()
    }
}

/// The speech for a request in `format`, answered with `audios`.
async fn spoken(format: AudioFormat, audios: &[&[u8]]) -> Result<Speech, ProviderError> {
    let audios: Vec<String> = audios.iter().map(|audio| STANDARD.encode(audio)).collect();
    let body = json!({ "request_id": "0000", "audios": audios });
    let server = replay(&json_answer(200, &body)).await;
    provider(&server).synthesize(in_format(format)).await
}

/// The JSON body the adapter sends for `request`.
async fn sent(request: TtsRequest) -> Value {
    let audio: &[u8] = if request.format == AudioFormat::Wav {
        WAV
    } else {
        b"\0\0"
    };
    let body = json!({ "audios": [STANDARD.encode(audio)] });
    let server = replay(&json_answer(200, &body)).await;
    provider(&server).synthesize(request).await.unwrap();
    let seen = server.last_request().unwrap();
    assert!(seen.path.ends_with("/text-to-speech"), "{}", seen.path);
    assert!(
        seen.header_names
            .contains(&"api-subscription-key".to_owned())
    );
    serde_json::from_slice(&seen.body).unwrap()
}

#[tokio::test]
async fn the_body_holds_the_text_the_voice_and_the_format() {
    assert_eq!(
        sent(request()).await,
        json!({
            "text": "This is a test.",
            "language_code": "en-IN",
            "speaker": SPEECH_VOICE,
            "model": SPEECH_MODEL,
            "speech_sample_rate": 24_000,
            "output_audio_codec": "wav",
        })
    );
    for (format, codec, rate) in [
        (AudioFormat::Mp3, "mp3", 24_000),
        (AudioFormat::Flac, "flac", 24_000),
        (AudioFormat::Opus, "opus", 24_000),
        (PCM, "linear16", 48_000),
    ] {
        let body = sent(in_format(format)).await;
        assert_eq!(body["output_audio_codec"], codec);
        assert_eq!(body["speech_sample_rate"], rate);
    }
}

#[tokio::test]
async fn the_language_is_the_one_named_or_that_of_the_script() {
    for (text, language, code) in [
        ("Hello.", Some("ta"), "ta-IN"),
        ("Hello.", Some("or-IN"), "od-IN"),
        ("Hello.", None, "en-IN"),
        (SPOKEN_IN_HINDI, None, "hi-IN"),
        (SPOKEN_IN_GUJARATI, None, "gu-IN"),
        ("ଏହା ଏକ ପରୀକ୍ଷା", None, "od-IN"),
        // Sarvam does not speak Greek, so the text goes as English.
        ("Καλημέρα", None, "en-IN"),
    ] {
        let body = sent(TtsRequest {
            input: text.into(),
            language: language.map(str::to_owned),
            ..request()
        })
        .await;
        assert_eq!(body["language_code"], code, "{text} {language:?}");
    }
}

#[tokio::test]
async fn a_speed_goes_as_pace_unless_it_asks_for_nothing() {
    for (speed, pace) in [
        (Some(0.5), json!(0.5)),
        (Some(2.0), json!(2.0)),
        (Some(1.0), Value::Null),
    ] {
        let body = sent(TtsRequest { speed, ..request() }).await;
        assert_eq!(body["pace"], pace);
    }
}

#[tokio::test]
async fn what_sarvam_does_not_have_is_refused_before_anything_is_sent() {
    let speed = |speed| TtsRequest {
        speed: Some(speed),
        ..request()
    };
    // Each model's default voice, asked of the other.
    let of_the_older = TtsRequest {
        voice: OLDER_SPEECH_VOICE.into(),
        ..request()
    };
    let of_the_newer = TtsRequest {
        model: OLDER_SPEECH_MODEL.into(),
        ..request()
    };
    let odd_rate = AudioFormat::Pcm16 {
        sample_rate: 11_025,
    };
    let lacking = ErrorKind::UnsupportedCapability;
    for (request, kind) in [
        (speed(0.4), lacking),
        (speed(2.1), lacking),
        (speed(f32::NAN), lacking),
        (of_the_older, lacking),
        (of_the_newer, lacking),
        (in_format(AudioFormat::Ogg), lacking),
        (in_format(AudioFormat::Webm), lacking),
        (in_format(AudioFormat::M4a), lacking),
        (in_format(odd_rate), ErrorKind::UnsupportedFormat),
    ] {
        let server = silent().await;
        let whole = provider(&server).synthesize(request.clone()).await;
        assert_eq!(whole.unwrap_err().kind(), kind, "{request:?}");
        let streamed = provider(&server).stream(request).await;
        assert_eq!(streamed.err().unwrap().kind(), kind);
        assert!(server.last_request().is_none());
    }
}

#[tokio::test]
async fn the_audio_is_decoded_and_instructions_are_named_as_ignored() {
    let speech = spoken(AudioFormat::Wav, &[WAV]).await.unwrap();
    assert_eq!(speech.audio.as_ref(), WAV);
    assert!(speech.ignored.is_empty());

    let body = json!({ "audios": [STANDARD.encode(WAV)] });
    let server = replay(&json_answer(200, &body)).await;
    let told = TtsRequest {
        instructions: Some("Whisper.".into()),
        ..request()
    };
    let speech = provider(&server).synthesize(told).await.unwrap();
    assert_eq!(speech.ignored, [TtsField::Instructions]);
}

#[tokio::test]
async fn several_pieces_are_joined_when_their_format_can_be() {
    let joined = spoken(PCM, &[b"\x01\0", b"\x02\0"]).await.unwrap();
    assert_eq!(joined.audio.as_ref(), b"\x01\0\x02\0");
    let joined = spoken(AudioFormat::Wav, &[WAV, WAV]).await.unwrap();
    assert_eq!(joined.audio.len(), 44 + 8);
    let error = spoken(AudioFormat::Mp3, &[b"a", b"b"]).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidResponse);
}

#[tokio::test]
async fn an_answer_without_usable_audio_is_an_invalid_response() {
    for (format, audios) in [
        (AudioFormat::Mp3, &[][..]),
        (AudioFormat::Mp3, &[&b""[..]][..]),
        (AudioFormat::Wav, &[&b"ID3"[..]][..]),
        (PCM, &[WAV][..]),
    ] {
        let error = spoken(format, audios).await.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidResponse, "{format:?}");
    }
    for body in [json!({}), json!({ "audios": ["not base64!"] })] {
        let server = replay(&json_answer(200, &body)).await;
        let error = provider(&server).synthesize(request()).await.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidResponse, "{body}");
    }
}

#[tokio::test]
async fn streamed_speech_is_the_body_of_the_stream_endpoint() {
    let server = replay(&answer(200, "audio/wav", WAV)).await;

    let mut speech = provider(&server).stream(request()).await.unwrap();

    assert!(speech.as_made);
    let mut audio = Vec::new();
    while let Some(piece) = speech.audio.next().await.unwrap() {
        audio.extend_from_slice(&piece);
    }
    assert_eq!(audio, WAV);
    let seen = server.last_request().unwrap();
    assert!(seen.path.ends_with("/text-to-speech/stream"));
    let body: Value = serde_json::from_slice(&seen.body).unwrap();
    assert_eq!(body, sent(request()).await);
}

#[tokio::test]
async fn pcm_over_24000_hz_is_a_whole_answer() {
    let body = json!({ "audios": [STANDARD.encode(b"\0\0")] });
    let server = replay(&json_answer(200, &body)).await;
    let speech = provider(&server).stream(in_format(PCM)).await.unwrap();
    assert!(!speech.as_made);
    let path = server.last_request().unwrap().path;
    assert!(path.ends_with("/text-to-speech"), "{path}");
}

#[tokio::test]
async fn json_in_place_of_streamed_audio_is_an_invalid_response() {
    let server = replay(&json_answer(200, &json!({}))).await;
    let error = provider(&server).stream(request()).await.err().unwrap();
    assert_eq!(error.kind(), ErrorKind::InvalidResponse);
}

#[tokio::test]
async fn each_model_lists_its_own_voices_without_a_request() {
    let server = silent().await;
    let provider = provider(&server);
    let newer = provider.voices(BULBUL_4).await.unwrap();
    let older = provider.voices(BULBUL_3).await.unwrap();
    assert!(provider.voices("bulbul:v9").await.unwrap().is_empty());
    assert!(server.last_request().is_none());

    assert_eq!((newer.len(), older.len()), (222, 37));
    assert_eq!(newer[0].id, SPEECH_VOICE);
    assert_eq!(older[0].id, OLDER_SPEECH_VOICE);
    assert!(older.iter().all(|voice| voice.languages == LANGUAGES));
    assert_eq!(newer[0].languages, ["en-IN", "hi-IN"]);
    assert!(newer.iter().all(|voice| !voice.languages.is_empty()));
    let gujarati = newer.iter().filter(|voice| voice.languages == ["gu-IN"]);
    assert_eq!(gujarati.count(), 3);
}

#[test]
fn no_voice_is_listed_twice() {
    for model in [BULBUL_4, BULBUL_3] {
        let mut ids: Vec<String> = of(model).into_iter().map(|voice| voice.id).collect();
        let count = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), count, "{model}");
    }
}
