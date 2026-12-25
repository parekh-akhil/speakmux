//! What the live tests of live transcription share: one session through a
//! relay, at the speed of speech, and the check that what the provider said
//! is fit to be committed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::time::Duration;

use serde_json::Value;
use speakmux_core::speech::{Credential, ProviderContext, SttProvider, http_client};
use speakmux_core::testkit::{Frame, Relay, SttCase, checks, save_frames};
use url::Url;

/// The recording that the conformance checks of `stt.live` and
/// `stt.live_partials` replay.
const NAME: &str = "stt_live";

/// The fields whose values tie a message to the account or the call, by the
/// end of their names in lower case.
const IDS: [&str; 6] = [
    "id",
    "sha256",
    "transaction_key",
    "handle",
    "timestamp",
    "created",
];

/// Characters in a row that are an id wherever they stand.
const LONG: usize = 24;

/// Transcribes the clip of `case` in a session with the provider that
/// `build` makes for `base_url`, and checks it; with `partials` also that
/// words come early. The session is saved in `keep`, when it is given. What
/// was said when is printed, without the words, also when a check fails.
///
/// # Panics
///
/// Panics when a check fails, and when the session is not fit to be saved.
pub(crate) async fn transcribe<P: SttProvider>(
    base_url: &str,
    build: impl FnOnce(Url, ProviderContext) -> P,
    key: String,
    case: &SttCase,
    partials: bool,
    keep: Option<&Path>,
) {
    let relay = Relay::to(Url::parse(base_url).unwrap()).await;
    let credential = Credential::new(key);
    let context = ProviderContext::new(http_client().unwrap(), credential.clone());
    let provider = relay.provider(build, context);
    let printed = Printed(&relay);
    checks::stt_live_spoken(&provider, case, partials).await;
    drop(printed);
    if let Some(dir) = keep {
        let frames = relay.frames();
        let fit = fit_to_save(frames)
            .unwrap_or_else(|reason| panic!("{NAME}: {reason}, so nothing was saved"));
        save_frames(dir, NAME, &fit, &credential).unwrap();
    }
}

/// Prints the session of a relay when dropped, so also when a check fails.
struct Printed<'a>(&'a Relay);

impl Drop for Printed<'_> {
    fn drop(&mut self) {
        for line in outline(&self.0.timeline()) {
            println!("  {line}");
        }
    }
}

/// What was said when, a line each: the type of each message and how many
/// characters of text it holds, never the text. Audio sent in a row is one
/// line.
fn outline(timeline: &[(Duration, Frame)]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut pieces = 0;
    for (index, (at, frame)) in timeline.iter().enumerate() {
        let line = match frame {
            Frame::HeardAudio(_) => {
                pieces += 1;
                let more = matches!(timeline.get(index + 1), Some((_, Frame::HeardAudio(_))));
                if more {
                    continue;
                }
                format!("sent {} pieces of audio", std::mem::take(&mut pieces))
            }
            Frame::HeardText(_) => "sent a message".to_owned(),
            Frame::Said(text) | Frame::SaidBinary(text) => format!("got {}", kind(text)),
            Frame::Closed(code) => format!("closed with {code}"),
        };
        lines.push(format!("{:6.2} s  {line}", at.as_secs_f64()));
    }
    lines
}

/// The type of `message`, or the names of its fields when it has none, and
/// the length of its text.
fn kind(message: &str) -> String {
    let Ok(Value::Object(fields)) = serde_json::from_str(message) else {
        return "what is not a JSON object".to_owned();
    };
    let kind = match fields.get("type").and_then(Value::as_str) {
        Some(kind) => kind.to_owned(),
        None => fields.keys().cloned().collect::<Vec<_>>().join(", "),
    };
    match fields.get("text").and_then(Value::as_str) {
        Some(text) => format!("{kind}, {} characters of text", text.chars().count()),
        None => kind,
    }
}

/// `frames` with every id replaced by zeros of the same length.
///
/// # Errors
///
/// Says why the session must not be saved: a message is no JSON, or still
/// holds something as long as an id. The reason repeats no part of it.
fn fit_to_save(frames: Vec<Frame>) -> Result<Vec<Frame>, &'static str> {
    frames
        .into_iter()
        .map(|frame| {
            Ok(match frame {
                Frame::Said(text) => Frame::Said(clean(text)?),
                Frame::SaidBinary(text) => Frame::SaidBinary(clean(text)?),
                other => other,
            })
        })
        .collect()
}

fn clean(mut text: String) -> Result<String, &'static str> {
    let message: Value = serde_json::from_str(&text).map_err(|_| "a message is not JSON")?;
    let mut ids = Vec::new();
    find_ids(&message, &mut ids);
    // The longest first, since an id can hold another.
    ids.sort_by_key(|id| std::cmp::Reverse(id.len()));
    for id in ids {
        let zeros: String = id
            .chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() {
                    '0'
                } else {
                    character
                }
            })
            .collect();
        text = text.replace(&id, &zeros);
    }
    let long = text
        .split(|character: char| !(character.is_ascii_alphanumeric() || character == '-'))
        .any(|word| {
            word.len() >= LONG && word.contains(|character: char| ('1'..='9').contains(&character))
        });
    if long {
        return Err("a message holds what may be an id");
    }
    Ok(text)
}

/// The values of `value` whose names end like one of [`IDS`], and the names
/// that are ids themselves.
fn find_ids(value: &Value, ids: &mut Vec<String>) {
    match value {
        Value::Array(values) => values.iter().for_each(|value| find_ids(value, ids)),
        Value::Object(fields) => {
            for (name, value) in fields {
                if name.len() >= LONG && name.contains('-') {
                    ids.push(name.clone());
                }
                let lower = name.to_ascii_lowercase();
                match value {
                    Value::String(text) if IDS.iter().any(|end| lower.ends_with(end)) => {
                        // A short value, such as a number, is no id and may
                        // stand elsewhere in the message.
                        if text.len() >= 8 {
                            ids.push(text.clone());
                        }
                    }
                    Value::Array(values) if lower == "models" => {
                        ids.extend(values.iter().filter_map(Value::as_str).map(str::to_owned));
                    }
                    other => find_ids(other, ids),
                }
            }
        }
        _ => {}
    }
}

mod tests {
    use std::path::PathBuf;

    use bytes::Bytes;
    use serde_json::json;
    use speakmux_core::speech::{AudioFormat, AudioInput};
    use speakmux_core::testkit::{Act, SocketServer, load_frames, run, test_context};

    use super::*;
    use crate::deepgram::provider_at;

    /// A clip of 4 seconds in English.
    fn short_case() -> SttCase {
        let clip = include_bytes!("../../../testdata/audio/en-weather.wav");
        let audio = AudioInput {
            bytes: Bytes::from_static(clip),
            format: AudioFormat::Wav,
        };
        SttCase::new("nova-3", audio, "en")
    }

    const ID: &str = "1b2c3d4e-0000-4000-8000-9a8b7c6d5e4f";

    fn results(text: &str, start: f64, field: &str) -> Act {
        let mut message = json!({
            "type": "Results", "start": start, "duration": 1.0,
            "metadata": { "request_id": ID, "model_uuid": ID },
            "channel": { "alternatives": [{ "transcript": text, "words": [] }] },
        });
        message[field] = json!(true);
        Act::Say(message.to_string())
    }

    /// Records a session with a made-up Deepgram through a relay, in a
    /// folder of its own.
    async fn recorded(name: &str) -> PathBuf {
        let deepgram = SocketServer::play(
            &[],
            vec![
                Act::Heard(16_000),
                results("it will", 0.0, "any"),
                Act::Heard(32_000),
                results("It will rain.", 0.0, "is_final"),
                Act::Told("Finalize"),
                results("", 1.0, "from_finalize"),
                Act::Told("CloseStream"),
                Act::Say(json!({ "type": "Metadata", "request_id": ID }).to_string()),
                Act::Close(1000),
            ],
        )
        .await;
        let relay = Relay::to(deepgram.url()).await;
        let provider = relay.provider(provider_at, test_context());
        checks::stt_live_partials(&provider, &short_case()).await;
        let seen = deepgram.seen();
        assert!(
            seen.header("authorization").is_some(),
            "the key is passed on"
        );

        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/live-transcription")
            .join(name);
        let fit = fit_to_save(relay.frames()).unwrap();
        save_frames(&dir, NAME, &fit, &Credential::new("a-secret".to_owned())).unwrap();
        dir
    }

    /// Nothing that was said is printed: these lines may be pasted anywhere.
    #[test]
    fn the_outline_of_a_session_holds_no_words() {
        let at = Duration::from_millis;
        let timeline = [
            (at(0), Frame::Said(r#"{"type":"connected"}"#.to_owned())),
            (at(100), Frame::HeardAudio(1_024)),
            (at(200), Frame::HeardAudio(1_024)),
            (at(300), Frame::HeardText(17)),
            (
                at(1_400),
                Frame::Said(r#"{"type":"transcript","text":"secret"}"#.to_owned()),
            ),
            (
                at(1_500),
                Frame::SaidBinary(r#"{"b":"secret","a":1}"#.to_owned()),
            ),
            (at(1_600), Frame::Said("secret".to_owned())),
            (at(1_700), Frame::Closed(1000)),
        ];
        assert_eq!(
            outline(&timeline),
            [
                "  0.00 s  got connected",
                "  0.20 s  sent 2 pieces of audio",
                "  0.30 s  sent a message",
                "  1.40 s  got transcript, 6 characters of text",
                "  1.50 s  got a, b",
                "  1.60 s  got what is not a JSON object",
                "  1.70 s  closed with 1000",
            ]
        );
    }

    #[test]
    fn a_session_is_kept_without_ids_and_plays_again() {
        run(async {
            let dir = recorded("kept").await;

            let frames = load_frames(&dir, NAME).unwrap();
            let said = frames.iter().filter_map(|frame| match frame {
                Frame::Said(text) => Some(text),
                _ => None,
            });
            let said: Vec<&String> = said.collect();
            assert_eq!(said.len(), 4);
            assert!(said.iter().all(|text| !text.contains("1b2c3d4e")));
            assert!(said[1].contains("It will rain."));
            assert!(frames.contains(&Frame::HeardAudio(3_200)));
            assert_eq!(frames.last(), Some(&Frame::Closed(1000)));
        });
    }

    mod replayed {
        use super::{provider_at, recorded, run, short_case};

        speakmux_core::provider_conformance! {
            provider: provider_at,
            recordings: std::thread::spawn(|| run(recorded("replayed"))).join().unwrap(),
            stt: short_case(),
            cap: [stt.live_partials],
            unsupported: [],
        }
    }

    #[test]
    fn a_message_that_may_hold_an_id_is_not_saved() {
        for text in ["zq", r#"{"note":"0123456789abcdef0123456789abcdef"}"#] {
            assert!(fit_to_save(vec![Frame::Said(text.to_owned())]).is_err());
        }
        let long = r#"{"text":"supercalifragilisticexpialidocious"}"#;
        assert!(fit_to_save(vec![Frame::SaidBinary(long.to_owned())]).is_ok());
    }
}
