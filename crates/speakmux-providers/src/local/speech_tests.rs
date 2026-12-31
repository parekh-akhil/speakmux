//! What a model for speech is asked, what the sound becomes, and what is
//! refused before one is started. The stand-in speaks one sample for each byte
//! of a text, so the samples say which text was spoken.

use bytes::Bytes;
use speakmux_core::config::{ChunkingConfig, LanguageConfig};
use speakmux_core::routing::limits::{Limits, check_tts};
use speakmux_core::speech::{
    AudioFormat, ErrorKind, ProviderError, Refusal, TtsField, TtsProvider, TtsRequest, wav_duration,
};
use speakmux_local::models::{MODELS, Side};
use speakmux_local::wire::{Ask, Line};

use super::super::speech::{speaker, texts};
use super::{Computer, computer, listed};

const PCM: AudioFormat = AudioFormat::Pcm16 {
    sample_rate: 44_100,
};

fn say(text: &str) -> TtsRequest {
    TtsRequest {
        model: "supertonic-3".to_owned(),
        input: text.to_owned(),
        voice: "male-2".to_owned(),
        language: None,
        format: PCM,
        speed: None,
        instructions: None,
    }
}

/// The text whose bytes the samples of `pcm` are.
fn read(pcm: &[u8]) -> String {
    let samples = pcm.chunks(2).map(|sample| {
        assert_eq!(sample[1], 0);
        sample[0]
    });
    String::from_utf8(samples.collect()).unwrap()
}

impl Computer {
    fn lines(&self) -> Vec<Line> {
        let asked = self.asked.lock().unwrap();
        let line = |ask: &Ask| match ask {
            Ask::Speak(line) => line.clone(),
            other => panic!("{other:?}"),
        };
        asked.iter().map(line).collect()
    }

    /// The error of `request`, for which no model was asked.
    async fn refuses(&self, request: TtsRequest) -> ProviderError {
        let error = self.local.synthesize(request.clone()).await.unwrap_err();
        let streamed = self.local.stream(request).await.unwrap_err();
        assert_eq!(error.message(), streamed.message());
        assert!(error.refusal().is_some(), "{error}");
        assert!(self.asked.lock().unwrap().is_empty());
        error
    }
}

/// The pieces of the audio of `request`, and the error it ends with.
async fn streamed(computer: &Computer, request: TtsRequest) -> (Vec<Bytes>, Option<ProviderError>) {
    let mut stream = computer.local.stream(request).await.unwrap();
    assert!(stream.as_made);
    let mut pieces = Vec::new();
    loop {
        match stream.audio.next().await {
            Ok(Some(piece)) => pieces.push(piece),
            Ok(None) => return (pieces, None),
            Err(error) => return (pieces, Some(error)),
        }
    }
}

#[tokio::test]
async fn cap_tts_synthesis() {
    let computer = computer();
    let mut request = say("Good morning.");
    request.language = Some("en-IN".to_owned());
    let speech = computer.local.synthesize(request).await.unwrap();

    assert_eq!(read(&speech.audio), "Good morning.");
    assert_eq!((speech.format, speech.tokens), (PCM, None));
    assert!(speech.ignored.is_empty());
    let line = Line {
        text: "Good morning.".to_owned(),
        voice: 6,
        language: "en".to_owned(),
        speed: 1.0,
    };
    assert_eq!(computer.lines(), [line]);
}

/// The model reads a text whose language nobody named as it finds it.
#[tokio::test]
async fn a_text_without_a_language_is_spoken() {
    let computer = computer();
    for language in [None, Some(String::new())] {
        let mut request = say("Good morning.");
        request.language = language;
        computer.local.synthesize(request).await.unwrap();
    }
    assert!(computer.lines().iter().all(|line| line.language == "na"));
}

#[tokio::test]
async fn a_language_the_model_does_not_speak_is_refused() {
    let mut gujarati = say("\u{0AB8}\u{0AC1}\u{0AAA}\u{0ACD}\u{0AB0}\u{0AAD}\u{0ABE}\u{0AA4}");
    gujarati.language = Some("gu-IN".to_owned());
    let error = computer().refuses(gujarati.clone()).await;
    assert_eq!(error.kind(), ErrorKind::UnsupportedLanguage);

    // A route sees it before it asks.
    let limits = Limits::from(listed("supertonic-3"));
    let refused = check_tts(
        &limits,
        &gujarati,
        None,
        None,
        &ChunkingConfig::default(),
        &LanguageConfig::default(),
    )
    .unwrap_err();
    assert_eq!(refused.kind(), ErrorKind::UnsupportedLanguage);
    for model in MODELS.iter().filter(|model| model.side == Side::Tts) {
        let listed = &listed(model.name).languages;
        assert!(speaker(model.name).languages.iter().eq(listed.iter()));
    }
}

/// A voice of Paradee reads every text as its own language.
#[tokio::test]
async fn a_voice_with_one_language_refuses_another() {
    let paradee = |voice: &str, language: Option<&str>, text: &str| TtsRequest {
        model: "paradee-1.3".to_owned(),
        voice: voice.to_owned(),
        language: language.map(str::to_owned),
        ..say(text)
    };
    let hindi = "नमस्ते, meeting कल है।";
    for (voice, language, text) in [
        ("hf_alpha", Some("en"), hindi),
        ("af_heart", Some("hi-IN"), "Good morning."),
        ("af_heart", None, "नमस्ते, आप कैसे हैं? OK"),
        ("hf_alpha", None, "સુપ્રભાત"),
        ("af_heart", Some("gu"), "Good morning."),
    ] {
        let error = computer().refuses(paradee(voice, language, text)).await;
        assert_eq!(error.kind(), ErrorKind::UnsupportedLanguage, "{text}");
    }
    let computer = computer();
    for (voice, language, text) in [
        ("hf_alpha", Some("hi-IN"), hindi),
        ("hf_alpha", None, "OK"),
        ("bf_isabella", Some("en-US"), "Good morning."),
        ("em_alex", None, "¿Qué día es hoy?"),
        ("af_heart", None, "2026"),
    ] {
        let spoken = computer.local.synthesize(paradee(voice, language, text));
        assert!(spoken.await.is_ok(), "{text}");
    }
    let voices: Vec<_> = computer.lines().iter().map(|line| line.voice).collect();
    assert_eq!(voices, [4, 4, 1, 7, 0]);
}

#[tokio::test]
async fn cap_tts_voices() {
    let computer = computer();
    let voices = computer.local.voices("supertonic-3").await.unwrap();
    assert_eq!(voices.len(), 10);
    for (place, voice) in voices.iter().enumerate() {
        assert!(voice.languages.is_empty());
        let mut request = say("Good morning.");
        request.voice.clone_from(&voice.id);
        computer.local.synthesize(request).await.unwrap();
        assert_eq!(computer.lines()[place].voice as usize, place);
    }
    assert_eq!((&*voices[4].id, &*voices[5].id), ("female-5", "male-1"));
    let paradee = computer.local.voices("paradee-1.3").await.unwrap();
    let paradee: Vec<_> = paradee
        .iter()
        .map(|voice| (&*voice.id, &*voice.languages[0]))
        .collect();
    assert_eq!(paradee.len(), 8);
    assert_eq!(paradee[4], ("hf_alpha", "hi"));
    let none = computer.local.voices("whisper-turbo").await.unwrap();
    assert!(none.is_empty());

    let mut unknown = say("Good morning.");
    unknown.voice = "alloy".to_owned();
    let error = super::computer().refuses(unknown).await;
    assert_eq!(error.refusal(), Some(Refusal::UnknownVoice));
}

#[tokio::test]
async fn cap_tts_speed() {
    let computer = computer();
    for speed in [0.7, 2.0] {
        let mut request = say("Good morning.");
        request.speed = Some(speed);
        computer.local.synthesize(request).await.unwrap();
    }
    let asked: Vec<_> = computer.lines().iter().map(|line| line.speed).collect();
    assert_eq!(asked, [0.7, 2.0]);

    for speed in [0.25, 0.69, 2.01, 4.0, f32::NAN] {
        let mut request = say("Good morning.");
        request.speed = Some(speed);
        let error = super::computer().refuses(request).await;
        assert_eq!(error.kind(), ErrorKind::UnsupportedCapability, "{speed}");
    }
}

#[tokio::test]
async fn cap_tts_format_wav() {
    let computer = computer();
    let mut request = say("Good morning.");
    request.format = AudioFormat::Wav;
    let whole = computer.local.synthesize(request.clone()).await.unwrap();
    assert_eq!(read(&whole.audio[44..]), "Good morning.");
    let seconds = wav_duration(&whole.audio).unwrap().as_secs_f64();
    assert!((seconds - 13.0 / 44_100.0).abs() < 1e-6, "{seconds}");

    // The length is not known when the first piece is given.
    let (pieces, error) = streamed(&computer, request).await;
    assert!(error.is_none() && pieces.len() == 1, "{error:?}");
    assert_eq!(pieces[0][40..44], [0xFF; 4]);
    assert_eq!(pieces[0][44..], whole.audio[44..]);
}

#[tokio::test]
async fn cap_tts_format_pcm() {
    let computer = computer();
    let text = "a".repeat(100);
    for sample_rate in [8_000, 16_000, 22_050, 24_000, 32_000, 48_000] {
        let mut request = say(&text);
        request.format = AudioFormat::Pcm16 { sample_rate };
        let speech = computer.local.synthesize(request.clone()).await.unwrap();
        let samples = speech.audio.len() / 2;
        let expected = 100 * sample_rate as usize / 44_100;
        assert!(samples.abs_diff(expected) <= 1, "{sample_rate}: {samples}");
        let (pieces, _) = streamed(&computer, request).await;
        assert_eq!(pieces.concat(), speech.audio);
    }
    let mut odd = say(&text);
    odd.format = AudioFormat::Pcm16 {
        sample_rate: 44_099,
    };
    let error = super::computer().refuses(odd).await;
    assert_eq!(error.kind(), ErrorKind::UnsupportedFormat);
}

async fn refuses_format(format: AudioFormat) {
    let mut request = say("Good morning.");
    request.format = format;
    let error = computer().refuses(request).await;
    assert_eq!(error.kind(), ErrorKind::UnsupportedCapability);
}

#[tokio::test]
async fn unsupported_tts_format_mp3() {
    refuses_format(AudioFormat::Mp3).await;
}

#[tokio::test]
async fn unsupported_tts_format_opus() {
    refuses_format(AudioFormat::Opus).await;
}

#[tokio::test]
async fn cap_tts_chunking() {
    let computer = computer();
    let text = "This sentence has forty characters in it. ".repeat(20);
    let speech = computer.local.synthesize(say(&text)).await.unwrap();

    let lines = computer.lines();
    let lengths: Vec<_> = lines.iter().map(|line| line.text.len()).collect();
    assert!(lengths[0] <= 120 && lengths.len() > 2, "{lengths:?}");
    assert!(lengths.iter().all(|&length| length <= 300), "{lengths:?}");
    let spoken: Vec<_> = lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(spoken.join(" "), text.trim());
    assert_eq!(read(&speech.audio), spoken.concat());
}

#[tokio::test]
async fn cap_tts_stream() {
    let computer = computer();
    let text = "This sentence has forty characters in it. ".repeat(20);
    let mut stream = computer.local.stream(say(&text)).await.unwrap();
    // The first sentences are given before the others are asked for.
    let first = stream.audio.next().await.unwrap().unwrap();
    assert_eq!(computer.lines().len(), 1);
    assert_eq!(read(&first), computer.lines()[0].text);
    while stream.audio.next().await.unwrap().is_some() {}
    let spoken: String = computer
        .lines()
        .iter()
        .map(|line| line.text.clone())
        .collect();
    assert_eq!(spoken.replace(' ', ""), text.replace(' ', ""));
}

#[tokio::test]
async fn a_failure_after_the_first_sentences_ends_the_stream() {
    let computer = computer();
    let long = "a".repeat(119);
    for (last, message) in [("Fail.", "said by the process"), ("End.", "ended")] {
        let (pieces, error) = streamed(&computer, say(&format!("{long}. {last}"))).await;
        assert_eq!(pieces.len(), 1, "{last}");
        let error = error.unwrap();
        assert_eq!(error.kind(), ErrorKind::Upstream);
        assert!(error.message().contains(message), "{error}");

        // Before them it is an error of the call, so that a route goes on.
        assert!(computer.local.stream(say(last)).await.is_err());
    }
}

/// The model makes a sound for signs alone that is no word.
#[tokio::test]
async fn a_text_with_nothing_to_speak_is_refused() {
    for text in ["", " \n", "...", "\u{1F600}"] {
        let error = computer().refuses(say(text)).await;
        assert_eq!(error.kind(), ErrorKind::UnsupportedCapability, "{text}");
    }
    let long = format!("{}. ...", "a".repeat(119));
    assert_eq!(texts(&long).len(), 1);
}

/// A no-break space is no whitespace to the splitter, and one to Rust.
#[test]
fn no_part_of_a_text_is_lost() {
    let words = "word ".repeat(60);
    for text in [
        words.clone(),
        format!("\u{A0}{words}"),
        format!("\n {words}"),
    ] {
        let spoken: Vec<_> = texts(&text).into();
        assert_eq!(spoken.join(" ").trim(), words.trim());
    }
}

#[tokio::test]
async fn instructions_are_ignored_and_said_to_be() {
    let mut told = say("Good morning.");
    told.instructions = Some("Speak slowly.".to_owned());
    let speech = computer().local.synthesize(told.clone()).await.unwrap();
    assert_eq!(speech.ignored, [TtsField::Instructions]);
    let stream = computer().local.stream(told.clone()).await.unwrap();
    assert_eq!(stream.ignored, [TtsField::Instructions]);
    told.instructions = Some(" ".to_owned());
    let speech = computer().local.synthesize(told).await.unwrap();
    assert!(speech.ignored.is_empty());
}

#[tokio::test]
async fn a_model_for_speech_that_is_not_there_says_so() {
    let computer = computer();
    std::fs::remove_dir_all(computer.folder.path().join("supertonic-3")).unwrap();
    let error = computer.refuses(say("Good morning.")).await;
    assert_eq!(error.refusal(), Some(Refusal::ModelNotHere));

    for model in MODELS.iter().filter(|model| model.side == Side::Stt) {
        let mut request = say("Good morning.");
        request.model = model.name.to_owned();
        let error = computer.refuses(request).await;
        assert_eq!(error.kind(), ErrorKind::UnsupportedCapability);
    }
}
