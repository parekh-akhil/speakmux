//! The checks of live transcription.

use std::time::Duration;

use bytes::Bytes;
use tokio::time::Instant;

use super::case::SttCase;
use crate::speech::{
    AudioFormat, LiveEvent, LiveRequest, LiveSession, Resampler, SttProvider, Turns, wav_pcm,
};

/// The audio in one message, in milliseconds.
const PIECE: u32 = 100;

/// How long a session may take after its last audio.
const LAST_WORDS: Duration = Duration::from_secs(15);

/// What a session said of a clip.
#[derive(Debug, Default)]
struct Told {
    /// The text of every phrase, in order, with whether the client ended it.
    phrases: Vec<(String, bool)>,
    /// The settled words of every phrase.
    settled: Vec<String>,
    /// How many times it gave words that may still change.
    partials: usize,
    /// The time from the first audio to the first words.
    first: Option<Duration>,
}

/// `stt.live`: a clip sent in pieces, with the end of the phrase after it,
/// comes back as text. The settled words of each phrase are its text, exactly
/// one phrase answers the end the client gave, and the session ends once no
/// more audio comes.
pub async fn stt_live(provider: &dyn SttProvider, case: &SttCase) {
    let told = listen("stt.live", provider, case, false).await;
    assert_live("stt.live", &told);
}

/// `stt.live_partials`: words that may still change come before the end of
/// the last phrase, and what `stt.live` says holds too.
pub async fn stt_live_partials(provider: &dyn SttProvider, case: &SttCase) {
    let told = listen("stt.live_partials", provider, case, false).await;
    assert_live("stt.live_partials", &told);
    assert_partials(&told);
}

/// `stt.live` against a real provider: the clip goes at the speed of speech,
/// and the time to the first words is printed. With `partials` it checks
/// `stt.live_partials` too.
pub async fn stt_live_spoken(provider: &dyn SttProvider, case: &SttCase, partials: bool) {
    let told = listen("stt.live", provider, case, true).await;
    println!(
        "{} live: first words after {:?}, {} early texts, {} phrases",
        case.model,
        told.first,
        told.partials,
        told.phrases.len()
    );
    assert_live("stt.live", &told);
    if partials {
        assert_partials(&told);
    }
}

fn assert_live(capability: &str, told: &Told) {
    let texts: Vec<&String> = told.phrases.iter().map(|(text, _)| text).collect();
    assert!(
        texts.iter().any(|text| !text.trim().is_empty()),
        "{capability}: no words came"
    );
    assert_eq!(
        told.settled.iter().collect::<Vec<_>>(),
        texts,
        "{capability}: the settled words of a phrase are not its text"
    );
    let committed = told.phrases.iter().filter(|(_, committed)| *committed);
    assert_eq!(
        committed.count(),
        1,
        "{capability}: not exactly one phrase answers the end the client gave"
    );
}

fn assert_partials(told: &Told) {
    assert!(
        told.partials > 0,
        "stt.live_partials: no words came before they were settled"
    );
}

/// Sends the clip of `case` in a session of its own; `spoken` at the speed of
/// speech.
async fn listen(
    capability: &str,
    provider: &dyn SttProvider,
    case: &SttCase,
    spoken: bool,
) -> Told {
    let clip = (case.audio.format == AudioFormat::Wav)
        .then(|| wav_pcm(&case.audio.bytes))
        .flatten();
    let Some((rate, samples)) = clip else {
        panic!("{capability}: the clip of the case is not a WAV file of mono 16-bit PCM");
    };
    let request = LiveRequest {
        model: case.model.clone(),
        language: Some(case.language.clone()).filter(|language| !language.is_empty()),
        prompt: None,
        sample_rate: rate,
        turns: Turns::Detected {
            silence_ms: Some(500),
            optional: true,
        },
    };
    let LiveSession {
        sample_rate,
        mut input,
        mut events,
        ..
    } = match provider.live(request).await {
        Ok(session) => session,
        Err(error) => panic!("{capability}: no session was opened: {error}"),
    };
    let samples = match Resampler::new(rate, sample_rate) {
        Some(mut resampler) => resampler.push(samples),
        None => Bytes::copy_from_slice(samples),
    };
    let began = Instant::now();
    let piece = usize::try_from(sample_rate / 1_000 * PIECE * 2).unwrap_or(usize::MAX);
    let speak = async {
        for audio in samples.chunks(piece) {
            input.audio(Bytes::copy_from_slice(audio)).await?;
            if spoken {
                tokio::time::sleep(Duration::from_millis(PIECE.into())).await;
            }
        }
        input.commit().await?;
        input.finish().await
    };
    let hear = async {
        let mut told = Told::default();
        let mut settled = String::new();
        while let Some(event) = events.next().await? {
            match event {
                LiveEvent::SpeechStarted { .. } => continue,
                LiveEvent::Partial { .. } => told.partials += 1,
                LiveEvent::Settled { text } => settled.push_str(&text),
                LiveEvent::Phrase(phrase) => {
                    told.settled.push(std::mem::take(&mut settled));
                    told.phrases.push((phrase.text, phrase.committed));
                }
            }
            told.first.get_or_insert_with(|| began.elapsed());
        }
        Ok(told)
    };
    let hear = async {
        tokio::pin!(hear);
        hear.await
    };
    let limit = Duration::from_secs_f64(f64::from(
        u32::try_from(samples.len() / 2).unwrap_or(u32::MAX) / sample_rate,
    )) + LAST_WORDS;
    let both = async { tokio::try_join!(speak, hear) };
    match tokio::time::timeout(limit, both).await {
        Ok(Ok(((), told))) => told,
        Ok(Err(error)) => panic!("{capability}: the session broke: {error}"),
        Err(_) => panic!("{capability}: the session does not end"),
    }
}
