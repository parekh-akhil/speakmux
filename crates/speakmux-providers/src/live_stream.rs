//! What the live tests of streamed speech share: a text long enough to come
//! in pieces, and a measure of when they come. The capture server gives an
//! answer once it is whole, so these calls go to the provider directly and
//! save nothing.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use speakmux_core::speech::{AudioFormat, TtsProvider, TtsRequest, wav_duration};
use speakmux_core::testkit::TtsCase;

/// About 15 seconds of speech, 226 characters.
const TEXT: &str = "The first train leaves the old station a little after six in the morning. \
    It follows the river for an hour, crosses two iron bridges, and climbs slowly into the hills. \
    Bring a warm coat, because the last stop is always cold.";

/// Speaks [`TEXT`] in `format` with the model and voice of `case`, and prints
/// when the first audio and the last came.
///
/// # Panics
///
/// Panics when the provider refuses or breaks off, when the speech is not
/// passed on as it is made or comes in one piece, and when a WAV answer
/// cannot be read as a WAV file.
pub(crate) async fn speech_comes_in_pieces(
    provider: &dyn TtsProvider,
    case: &TtsCase,
    format: AudioFormat,
) {
    let request = TtsRequest {
        input: TEXT.to_owned(),
        format,
        ..case.request()
    };
    let began = Instant::now();
    let mut speech = provider.stream(request).await.unwrap();
    assert!(speech.as_made, "{format:?} is a whole answer");
    let mut first: Option<Duration> = None;
    let mut pieces = 0_usize;
    let mut audio = Vec::new();
    while let Some(piece) = speech.audio.next().await.unwrap() {
        if piece.is_empty() {
            continue;
        }
        first.get_or_insert_with(|| began.elapsed());
        pieces += 1;
        audio.extend_from_slice(&piece);
    }
    println!(
        "{} {format:?}: first audio after {:?}, all {} bytes in {pieces} pieces after {:?}",
        case.model,
        first.unwrap(),
        audio.len(),
        began.elapsed(),
    );
    assert!(pieces > 1, "{format:?} came in one piece");
    if format == AudioFormat::Wav {
        assert!(wav_duration(&audio).is_some(), "the WAV file is not whole");
    }
}
