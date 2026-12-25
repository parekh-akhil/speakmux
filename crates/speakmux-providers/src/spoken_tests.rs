//! Audio passed on as it arrives: when each piece is given, how a WAV
//! answer is made of raw PCM, and the ends that are errors.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use bytes::Bytes;
use speakmux_core::speech::{
    AudioFormat, AudioSource, ErrorKind, ProviderError, http_client, wav_duration,
};
use speakmux_core::testkit::{Chunk, ChunkServer};

use super::{BodyAudio, EventAudio, EventReader, Heard, WAV_RATE, wav_header};
use crate::sse::Event;

const PCM: AudioFormat = AudioFormat::Pcm16 {
    sample_rate: WAV_RATE,
};

/// The header of a WAV file at [`WAV_RATE`] whose length is not known.
const WAV_HEADER: &[u8] = b"RIFF\xff\xff\xff\xffWAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\
    \xc0\x5d\x00\x00\x80\xbb\x00\x00\x02\x00\x10\x00data\xff\xff\xff\xff";

/// The start of a WAV file.
const WAV: &[u8] = b"RIFF\x24\x00\x00\x00WAVEfmt ";

/// Reads events whose data is the audio itself; `end` completes it.
struct Plain;

impl EventReader for Plain {
    fn read(&mut self, event: &Event) -> Result<Heard, ProviderError> {
        Ok(Heard {
            audio: Bytes::copy_from_slice(event.data.as_bytes()),
            complete: event.name == "end",
        })
    }
}

async fn answer(body: Vec<Chunk>) -> (ChunkServer, reqwest::Response) {
    let server = ChunkServer::start(200, "audio/x", body).await;
    let answer = http_client()
        .unwrap()
        .get(server.url())
        .send()
        .await
        .unwrap();
    (server, answer)
}

fn sent(bytes: &'static [u8]) -> Chunk {
    Chunk::Send(Bytes::from_static(bytes))
}

/// Everything `audio` gives until its end or its error.
async fn all(mut audio: impl AudioSource) -> (Vec<Bytes>, Option<ErrorKind>) {
    let mut pieces = Vec::new();
    loop {
        match audio.next().await {
            Ok(Some(piece)) => pieces.push(piece),
            Ok(None) => return (pieces, None),
            Err(error) => return (pieces, Some(error.kind())),
        }
    }
}

#[tokio::test]
async fn a_body_is_given_as_it_arrives() {
    let pause = Duration::from_millis(400);
    let body = vec![sent(b"one"), Chunk::Wait(pause), sent(b"two")];
    let (_server, answer) = answer(body).await;
    let mut audio = BodyAudio::new(answer, AudioFormat::Mp3);

    assert_eq!(audio.next().await.unwrap().unwrap(), "one");
    let first = Instant::now();
    assert_eq!(audio.next().await.unwrap().unwrap(), "two");
    assert!(first.elapsed() >= pause / 2, "{:?}", first.elapsed());
    assert_eq!(audio.next().await.unwrap(), None);
}

#[tokio::test]
async fn a_body_that_breaks_off_is_an_error_after_its_audio() {
    let body = vec![
        sent(b"one"),
        Chunk::Wait(Duration::from_millis(100)),
        Chunk::Break,
    ];
    let (_server, answer) = answer(body).await;

    let (pieces, error) = all(BodyAudio::new(answer, AudioFormat::Mp3)).await;

    assert_eq!(pieces, ["one"]);
    assert_eq!(error, Some(ErrorKind::Transport));
}

#[tokio::test]
async fn a_wav_file_is_refused_only_where_raw_pcm_was_asked_for() {
    let (_server, body) = answer(vec![sent(WAV)]).await;
    let (pieces, error) = all(BodyAudio::new(body, PCM)).await;
    assert_eq!((pieces.len(), error), (0, Some(ErrorKind::InvalidResponse)));

    let (_server, body) = answer(vec![sent(WAV)]).await;
    let (pieces, error) = all(BodyAudio::new(body, AudioFormat::Wav)).await;
    assert_eq!((pieces.len(), error), (1, None));

    let event = b"data: RIFF----WAVEfmt \n\nevent: end\ndata\n\n";
    for format in [PCM, AudioFormat::Wav] {
        let (_server, events) = answer(vec![sent(event)]).await;
        let (pieces, error) = all(EventAudio::new(events, Plain, format)).await;
        assert_eq!((pieces.len(), error), (0, Some(ErrorKind::InvalidResponse)));
    }
}

#[tokio::test]
async fn a_wav_answer_made_of_events_has_one_header_before_its_samples() {
    let events = b"data\n\ndata: aabb\n\ndata: ccdd\n\nevent: end\ndata: ee\n\ndata: ff\n\n";
    let (_server, body) = answer(vec![sent(events)]).await;
    let (pieces, error) = all(EventAudio::new(body, Plain, AudioFormat::Wav)).await;

    assert_eq!(error, None);
    let audio = pieces.concat();
    assert_eq!(audio.len(), 44 + 10);
    assert!(audio.starts_with(WAV_HEADER));
    assert!(audio.ends_with(b"aabbccddee"));

    let (_server, body) = answer(vec![sent(events)]).await;
    let (pieces, _) = all(EventAudio::new(body, Plain, PCM)).await;
    assert_eq!(pieces, ["aabb", "ccdd", "ee"]);
}

#[test]
fn the_header_says_mono_16_bit_at_the_rate() {
    assert_eq!(WAV_HEADER.len(), 44);
    let mut second = WAV_HEADER.to_vec();
    second.resize(44 + 2 * WAV_RATE as usize, 0);

    assert_eq!(wav_duration(&second), Some(Duration::from_secs(1)));
}

#[tokio::test]
async fn events_that_end_too_soon_or_hold_no_audio_are_errors() {
    let (_server, body) = answer(vec![sent(b"data: aa\n\n")]).await;
    let (pieces, error) = all(EventAudio::new(body, Plain, PCM)).await;
    assert_eq!((pieces.len(), error), (1, Some(ErrorKind::Transport)));

    let (_server, body) = answer(vec![sent(b"event: end\ndata\n\n")]).await;
    let (pieces, error) = all(EventAudio::new(body, Plain, AudioFormat::Wav)).await;
    assert_eq!((pieces.len(), error), (0, Some(ErrorKind::InvalidResponse)));
}

#[test]
fn a_wav_header_says_the_length_when_it_is_known() {
    let known = wav_header(44_100, Some(88_200));
    assert_eq!(known[4..8], (88_200_u32 + 36).to_le_bytes());
    assert_eq!(known[24..28], 44_100_u32.to_le_bytes());
    assert_eq!(known[40..], 88_200_u32.to_le_bytes());
    let file = [&known[..], &[0; 88_200]].concat();
    assert_eq!(wav_duration(&file), Some(Duration::from_secs(1)));

    for unknown in [None, Some(usize::MAX), Some(u32::MAX as usize)] {
        assert_eq!(wav_header(WAV_RATE, unknown), WAV_HEADER);
    }
}
