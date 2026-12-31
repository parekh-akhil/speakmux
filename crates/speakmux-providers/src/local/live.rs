//! Live tests: real models, in processes of the real program, through the
//! adapter.
//!
//! They are ignored by default, because the models are hundreds of megabytes.
//! `SPEAKMUX_PROGRAM` names a speakmux built with `--features local-speech`,
//! and `SPEAKMUX_LOCAL_MODELS` the folder `speakmux model get` downloads to:
//!
//! ```sh
//! cargo test -p speakmux-providers --lib local::live -- --ignored --test-threads=1
//! ```
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::Path;

use bytes::Bytes;
use speakmux_core::config::LocalConfig;
use speakmux_core::speech::{
    AudioFormat, AudioInput, ErrorKind, SttDetail, SttProvider, SttRequest, TtsProvider, TtsRequest,
};
use speakmux_local::host::{Host, Program};
use speakmux_local::models::MODELS;
use speakmux_local::shelf::Shelf;

use super::{Local, Speech};

fn path(variable: &str) -> OsString {
    env::var_os(variable).unwrap_or_else(|| panic!("{variable} is not set; see the module"))
}

fn local() -> Local {
    let speech = Speech {
        host: Host::new(Program {
            path: path("SPEAKMUX_PROGRAM").into(),
            args: vec!["local-worker".into()],
        }),
        models: MODELS,
        shelf: Shelf::new(path("SPEAKMUX_LOCAL_MODELS").into()),
    };
    Local::new(speech, &LocalConfig::default())
}

fn request(model: &str, language: Option<&str>, clip: &str) -> SttRequest {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/audio");
    SttRequest {
        model: model.to_owned(),
        audio: AudioInput {
            bytes: Bytes::from(fs::read(folder.join(clip)).unwrap()),
            format: AudioFormat::Wav,
        },
        language: language.map(str::to_owned),
        prompt: None,
        detail: SttDetail::Text,
    }
}

#[tokio::test]
#[ignore = "needs the models and the program"]
async fn live_whisper_hears_english_and_hindi() {
    let local = local();
    let english = request("whisper-turbo", None, "en-weather.wav");
    let heard = local.transcribe(english).await.unwrap();
    println!("{heard:?}");
    assert_eq!(heard.language.as_deref(), Some("en"));
    assert!(heard.text.to_lowercase().contains("weather"));

    let hindi = request("whisper-turbo", Some("hi-IN"), "hi-weather.wav");
    let heard = local.transcribe(hindi).await.unwrap();
    println!("{heard:?}");
    // Not the whole sentence: it gets a word of it wrong.
    assert!(heard.text.contains("कैसा है"));
}

#[tokio::test]
#[ignore = "needs the models and the program"]
async fn live_omnilingual_hears_gujarati() {
    let gujarati = request("omnilingual-1b", Some("gu"), "gu-weather.wav");
    let heard = local().transcribe(gujarati).await.unwrap();
    println!("{heard:?}");
    assert!(heard.text.contains("હવામાન"));
}

/// `en-long.wav` three times over is longer than one piece for the model.
#[tokio::test]
#[ignore = "needs the models and the program"]
async fn live_parakeet_hears_english_and_a_long_recording_to_its_end() {
    let local = local();
    let named = request("parakeet-v3", Some("en"), "en-names.wav");
    let heard = local.transcribe(named).await.unwrap();
    println!("{heard:?}");
    assert!(heard.text.contains("Priya Deshmukh"));

    let mut long = request("parakeet-v3", None, "en-long.wav");
    long.audio.bytes = three_times(&long.audio.bytes);
    let heard = local.transcribe(long).await.unwrap();
    println!("{heard:?}");
    assert_eq!(heard.text.matches("Speech recognition").count(), 3);
    assert!(heard.text.ends_with("of the sentence."));
}

/// The WAV file `once` with its samples, which end the file, three times.
fn three_times(once: &[u8]) -> Bytes {
    let start = once.windows(4).position(|name| name == b"data").unwrap() + 8;
    let (header, samples) = once.split_at(start);
    let size = u32::try_from(samples.len() * 3).unwrap();
    let mut whole = header.to_vec();
    whole.extend(samples.repeat(3));
    let all = u32::try_from(whole.len() - 8).unwrap();
    whole[4..8].copy_from_slice(&all.to_le_bytes());
    whole[start - 4..start].copy_from_slice(&size.to_le_bytes());
    whole.into()
}

#[tokio::test]
#[ignore = "needs the models and the program"]
async fn live_what_is_no_recording_is_an_unsupported_format() {
    let mut nothing = request("whisper-turbo", None, "en-weather.wav");
    nothing.audio.bytes = Bytes::from_static(b"no recording");
    let error = local().transcribe(nothing).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::UnsupportedFormat);
}

/// Each voice speaks a sentence fast, and Whisper writes it down to its end,
/// which the model itself leaves out when it hurries. Now and then a voice
/// swallows a word of a short Hindi sentence at its usual speed too, and
/// Whisper cannot write one down.
#[tokio::test]
#[ignore = "needs the models and the program"]
async fn live_every_voice_speaks_english_and_hindi_that_whisper_hears() {
    let local = local();
    let mut whole = 0;
    for voice in local.voices("supertonic-3").await.unwrap() {
        for (language, said, end) in [
            (
                "en",
                "The meeting starts at ten tomorrow morning.",
                "meeting",
            ),
            ("hi", "आज मुंबई में मौसम कैसा है?", "मौसम कैसा है"),
        ] {
            let speech = TtsRequest {
                model: "supertonic-3".to_owned(),
                input: said.to_owned(),
                voice: voice.id.clone(),
                language: None,
                format: AudioFormat::Wav,
                speed: Some(1.25),
                instructions: None,
            };
            let speech = local.synthesize(speech).await.unwrap();
            let mut heard = request("whisper-turbo", Some(language), "en-weather.wav");
            heard.audio.bytes = speech.audio;
            let heard = match local.transcribe(heard).await {
                Ok(heard) => heard.text,
                Err(error) => error.to_string(),
            };
            println!("{}: {heard}", voice.id);
            whole += usize::from(heard.contains(end));
        }
    }
    assert!(whole >= 17, "{whole} of 20 sentences were whole");
}

/// Paradee speaks English that Whisper hears whole. Its Hindi has blurred
/// sounds, so only words without them are looked for.
#[tokio::test]
#[ignore = "needs the models and the program"]
async fn live_paradee_speaks_its_four_languages() {
    let local = local();
    for (voice, language, said, part) in [
        (
            "af_heart",
            "en",
            "The meeting starts at ten tomorrow morning.",
            "tomorrow morning",
        ),
        (
            "bm_fable",
            "en",
            "The meeting starts at ten tomorrow morning.",
            "tomorrow morning",
        ),
        (
            "hf_alpha",
            "hi",
            "बच्चों को खेलना और पढ़ना दोनों पसंद है।",
            "दोनों पसंद है",
        ),
        (
            "ff_siwis",
            "fr",
            "Les enfants ont acheté des œufs au marché.",
            "au marché",
        ),
        (
            "em_alex",
            "es",
            "La biblioteca abre a las nueve de la mañana.",
            "de la mañana",
        ),
    ] {
        let speech = TtsRequest {
            model: "paradee-1.3".to_owned(),
            input: said.to_owned(),
            voice: voice.to_owned(),
            language: Some(language.to_owned()),
            format: AudioFormat::Wav,
            speed: None,
            instructions: None,
        };
        let speech = local.synthesize(speech).await.unwrap();
        let mut heard = request("whisper-turbo", Some(language), "en-weather.wav");
        heard.audio.bytes = speech.audio;
        let heard = local.transcribe(heard).await.unwrap().text;
        println!("{voice}: {heard}");
        assert!(heard.contains(part), "{voice}: {heard}");
    }
}
