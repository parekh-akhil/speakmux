//! A conversation with a voice agent, from the audio of a person to the audio
//! of the answer.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_live;
mod server_talk;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use server_live::{Client, MODEL};
use server_talk::{
    Clips, PLAYS, asked, audio, gateway, kinds, model, sound, speech, talk, until, writes,
};
use speakmux_core::speech::{AudioFormat, ErrorKind, wav_duration};
use speakmux_core::testkit::{Beat, Cue, ScriptedLive, ScriptedSpeech};
use wiremock::ResponseTemplate;

#[tokio::test]
async fn what_a_person_says_is_answered_by_voice() {
    let hear = ScriptedLive::new([vec![
        Cue::Heard(2),
        Cue::partial("do you"),
        Cue::phrase("Do you sell boots?"),
    ]]);
    let hear = Arc::new(hear);
    let speak = Arc::new(ScriptedSpeech::always(vec![speech()]));
    let model = model([writes(&["Yes, of ", "course. Which size", " do you wear?"])]).await;
    let gateway = gateway(hear.clone(), &speak, &model).await;
    let mut client = talk(&gateway).await;

    client.audio(b"aa").await;
    let events = until(&mut client, "response.done").await;

    assert_eq!(
        kinds(&events),
        [
            "input_audio_buffer.speech_started",
            "speakmux.transcript.partial",
            "input_audio_buffer.speech_stopped",
            "input_audio_buffer.committed",
            "conversation.item.added",
            "conversation.item.done",
            "conversation.item.input_audio_transcription.completed",
            "response.created",
            "response.output_item.added",
            "conversation.item.added",
            "response.content_part.added",
            "response.output_audio_transcript.delta",
            "response.output_audio.delta",
            "response.output_audio_transcript.delta",
            "response.output_audio.delta",
            "response.output_audio.done",
            "response.output_audio_transcript.done",
            "response.content_part.done",
            "response.output_item.done",
            "conversation.item.done",
            "response.done",
        ]
    );
    let done = &events.last().unwrap()["response"];
    assert_eq!(done["status"], "completed");
    assert_eq!(done["speakmux"]["audio_ms"], 2 * PLAYS);
    let transcript = &done["output"][0]["content"][0]["transcript"];
    assert_eq!(transcript, "Yes, of course. Which size do you wear?");
    assert_eq!(audio(&events), 2 * 24_000);

    let user = ("user".to_owned(), "Do you sell boots?".to_owned());
    assert_eq!(asked(&model).await, [user]);
    let spoken = speak.heard();
    let texts: Vec<_> = spoken
        .iter()
        .map(|request| request.input.as_str())
        .collect();
    assert_eq!(texts, ["Yes, of course.", "Which size do you wear?"]);
    assert!(spoken.iter().all(|request| request.voice == "zq-voice"));
    client.close().await;
}

/// The person hears a second and a half of an answer, then speaks: the rest
/// is not made, and the language model is told only what was heard.
#[tokio::test]
async fn a_person_can_interrupt_an_answer() {
    let hear = Arc::new(ScriptedLive::new([vec![
        Cue::Heard(2),
        Cue::phrase("Tell me a story."),
        Cue::Heard(4),
        Cue::partial("wait"),
        Cue::wait(300),
        Cue::phrase("Wait, a short one."),
    ]]));
    let speak = Arc::new(ScriptedSpeech::new([
        vec![speech()],
        vec![speech(), Beat::wait(60_000)],
        vec![speech()],
    ]));
    let model = model([
        writes(&["Once upon a time. There was a king who lived. He was old."]),
        writes(&["A king was old."]),
    ])
    .await;
    let gateway = gateway(hear.clone(), &speak, &model).await;
    let mut client = talk(&gateway).await;
    client.audio(b"aa").await;
    let mut events = Vec::new();
    while audio(&events) < 48_000 {
        events.push(client.next().await);
    }
    assert_eq!(speak.open(), 1);

    client.audio(b"aa").await;
    let events = until(&mut client, "response.done").await;

    let first = kinds(&events)[0];
    assert_eq!(first, "input_audio_buffer.speech_started");
    let done = &events.last().unwrap()["response"];
    assert_eq!(done["status"], "cancelled");
    assert_eq!(done["status_details"]["reason"], "turn_detected");
    assert_eq!(speak.open(), 0, "the speech goes on for nobody");
    let item = done["output"][0]["id"].as_str().unwrap().to_owned();

    client
        .send(json!({
            "type": "conversation.item.truncate",
            "item_id": item, "content_index": 0, "audio_end_ms": 750,
        }))
        .await;
    let events = until(&mut client, "response.done").await;
    assert!(kinds(&events).contains(&"conversation.item.truncated"));
    assert_eq!(events.last().unwrap()["response"]["status"], "completed");
    let said = |role: &str, text: &str| (role.to_owned(), text.to_owned());
    assert_eq!(
        asked(&model).await,
        [
            said("user", "Tell me a story."),
            said("assistant", "Once upon a time. There was a"),
            said("user", "Wait, a short one."),
        ]
    );
    client.close().await;
}

/// A model with no live transcription, as those on this computer are.
#[tokio::test]
async fn a_model_that_takes_clips_hears_each_phrase() {
    let hear = Arc::new(Clips {
        answers: Mutex::new(VecDeque::from([
            Ok(" Hello there. "),
            Err(ErrorKind::Upstream),
            Ok(""),
        ])),
        ..Clips::default()
    });
    let speak = Arc::new(ScriptedSpeech::always(vec![speech()]));
    let model = model([writes(&["Hello!"])]).await;
    let gateway = gateway(hear.clone(), &speak, &model).await;
    let mut client = talk(&gateway).await;

    let phrase = [sound(400, 3_000), sound(700, 0)].concat();
    client.audio(&phrase).await;
    let events = until(&mut client, "response.done").await;

    let started = &events[0];
    assert_eq!(started["type"], "input_audio_buffer.speech_started");
    assert_eq!(started["audio_start_ms"], 0);
    let user = ("user".to_owned(), "Hello there.".to_owned());
    assert_eq!(asked(&model).await, [user]);
    {
        let heard = hear.heard.lock().unwrap();
        assert_eq!(heard[0].model, MODEL);
        assert_eq!(heard[0].audio.format, AudioFormat::Wav);
        let length = wav_duration(&heard[0].audio.bytes).unwrap();
        assert_eq!(length.as_millis(), 900, "the speech and the silence");
    }

    // One that fails and one without words start no answer.
    client.audio(&phrase).await;
    let failed = "conversation.item.input_audio_transcription.failed";
    let events = until(&mut client, failed).await;
    assert_eq!(events.last().unwrap()["error"]["code"], "chain_exhausted");
    client.audio(&phrase).await;
    let completed = "conversation.item.input_audio_transcription.completed";
    let events = until(&mut client, completed).await;
    assert_eq!(events.last().unwrap()["transcript"], "");
    client.close().await;
    assert_eq!(model.received_requests().await.unwrap().len(), 1);
}

/// Push to talk: the client says when a phrase is over and when to answer.
#[tokio::test]
async fn a_client_can_take_the_turns_itself() {
    let hear = Arc::new(ScriptedLive::new([vec![
        Cue::Commits(1),
        Cue::wait(50),
        Cue::committed("Good morning."),
    ]]));
    let speak = Arc::new(ScriptedSpeech::always(vec![speech()]));
    let model = model([writes(&["Good morning to you."])]).await;
    let gateway = gateway(hear.clone(), &speak, &model).await;
    let mut client = talk(&gateway).await;
    client
        .send(json!({
            "type": "session.update",
            "session": {
                "type": "realtime",
                "instructions": "zq-app",
                "audio": { "input": { "turn_detection": null }, "output": { "voice": "other" } },
            },
        }))
        .await;
    let updated = client.next().await;
    assert_eq!(updated["session"]["instructions"], "zq-app");

    client.audio(b"aa").await;
    client.commit().await;
    client.send(json!({ "type": "response.create" })).await;
    let events = until(&mut client, "response.done").await;

    let kinds = kinds(&events);
    let place = |kind| kinds.iter().position(|known| *known == kind).unwrap();
    let words = place("conversation.item.input_audio_transcription.completed");
    assert!(words < place("response.created"), "{kinds:?}");
    let user = ("user".to_owned(), "Good morning.".to_owned());
    assert_eq!(asked(&model).await, [user]);
    let body = model.received_requests().await.unwrap()[0].body.clone();
    let body = String::from_utf8(body).unwrap();
    assert!(body.contains("zq-app") && !body.contains("zq-owner"));
    assert_eq!(speak.heard()[0].voice, "other");

    client.commit().await;
    assert_eq!(client.error().await, "invalid_request", "no audio came");
    client.close().await;
}

/// A failure ends the answer, not the conversation, and says no more than
/// what kind it is.
#[tokio::test]
async fn an_answer_that_fails_says_why_and_the_conversation_goes_on() {
    let hear = Arc::new(ScriptedLive::new([]));
    let speak = Arc::new(ScriptedSpeech::new([
        vec![Beat::fail(ErrorKind::Quota)],
        vec![speech()],
    ]));
    let refused = ResponseTemplate::new(401).set_body_string("zq-secret");
    let model = model([refused, writes(&["Hi there."]), writes(&["Hi again."])]).await;
    let gateway = gateway(hear, &speak, &model).await;
    let mut client = talk(&gateway).await;
    client
        .send(json!({
            "type": "conversation.item.create",
            "item": {
                "id": "mine", "type": "message", "role": "user",
                "content": [{ "type": "input_text", "text": "Hi." }],
            },
        }))
        .await;
    until(&mut client, "conversation.item.done").await;

    for code in [Some("provider_auth"), Some("provider_quota"), None] {
        client.send(json!({ "type": "response.create" })).await;
        let events = until(&mut client, "response.done").await;
        let done = &events.last().unwrap()["response"];
        let failed = &done["status_details"]["error"];
        assert_eq!(failed["code"].as_str(), code, "{done}");
        assert!(!done.to_string().contains("zq-secret"));
    }
    let user = ("user".to_owned(), "Hi.".to_owned());
    assert_eq!(asked(&model).await, [user], "nothing was answered before");

    client.send(json!({ "type": "response.cancel" })).await;
    assert_eq!(client.error().await, "invalid_request", "nothing to cancel");
    client.close().await;
}

#[tokio::test]
async fn an_agent_is_a_model_of_the_gateway() {
    let hear = Arc::new(ScriptedLive::new([]));
    let speak = Arc::new(ScriptedSpeech::new([]));
    let model = model([]).await;
    let gateway = gateway(hear, &speak, &model).await;

    let list: Value = reqwest::Client::new()
        .get(gateway.server.url("/v1/models"))
        .bearer_auth(server_common::KEY)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let models = list["data"].as_array().unwrap();
    let agent = models.iter().find(|model| model["id"] == "helper").unwrap();
    assert_eq!(agent["speakmux"]["kinds"], json!(["agent"]));

    for (query, status, code) in [
        ("?model=nobody", 404, "model_not_found"),
        ("?model=listen", 404, "model_not_found"),
        ("", 400, "invalid_request"),
        ("?intent=zq&model=helper", 400, "invalid_request"),
    ] {
        let refused = Client::open(&gateway.server, query, &[]).await;
        let (given, body) = refused.err().unwrap();
        assert_eq!(
            (given, body["error"]["code"].as_str()),
            (status, Some(code))
        );
    }
}
