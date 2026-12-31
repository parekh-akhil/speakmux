//! Voices made from a recording: a signed-in browser makes one at a local
//! server that answers as Gnani's pages say, an app speaks with it by name,
//! directly and through a chain, and once deleted it is refused. The answers
//! are written by hand: no live call was recorded yet.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_adapters;
mod server_capture;
mod server_common;
mod server_replay;
mod server_speech;

use reqwest::Client;
use reqwest::multipart::Form;
use serde_json::{Value, json};
use server_adapters::{
    GNANI, answered, gateway, gnani_at, groq, groq_at, head, holds_none, json_of, received_at,
    voices_of, wav,
};
use server_capture::capture;
use server_common::{KEY, KEY_VARIABLE, Running, browser, env, error_answer};
use server_replay::{file, with_fields};
use server_speech::say;
use speakmux_core::config::Strategy;
use speakmux_server::admin::Admin;
use speakmux_server::{ConfigFile, app, check};
use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const CLONED: &str = "gnani/vachana-vc-v1";
const TIMBRE: &str = "gnani/timbre-v3.0";
const MAKE: &str = "/api/v1/tts/voice-clone/embeddings";
const SPEAK: &str = "/api/v1/tts/inference";
const VOICES: &str = "/admin/api/cloned-voices";
const PASSWORD: &str = "correct horse battery staple";

/// The samples of a second of [`wav`].
const SECOND: u32 = 24_000;

/// What stands for the voice itself; it may be in no answer and no log line.
const PRINT: &str = "zq-print-gD8APw";

fn embedding() -> Value {
    json!({ "embedding": PRINT, "shape": [1, 768], "dtype": "torch.bfloat16" })
}

/// A server that makes a voice of any recording, after refusing `refusals`
/// of them as a key without the right, and speaks.
async fn gnani(refusals: u64) -> MockServer {
    let server = MockServer::start().await;
    let refused = json!({ "detail": { "error_code": "SCOPE_NOT_ALLOWED",
                                      "message": "This key may not clone.", "status_code": 403 } });
    let made = json!({ "success": true, "message": "Done",
                       "data": { "voice_clone_embedding": embedding() } });
    if refusals > 0 {
        Mock::given(method("POST"))
            .and(path(MAKE))
            .respond_with(ResponseTemplate::new(403).set_body_json(refused))
            .up_to_n_times(refusals)
            .mount(&server)
            .await;
    }
    for (at, answer) in [
        (MAKE, ResponseTemplate::new(200).set_body_json(made)),
        (
            SPEAK,
            ResponseTemplate::new(200).set_body_raw(wav(8), "audio/wav"),
        ),
    ] {
        let mock = Mock::given(method("POST")).and(path(at));
        mock.respond_with(answer).mount(&server).await;
    }
    server
}

/// A gateway whose Gnani entry has two keys, with the chain `mine` that tries
/// a cloned voice and then Timbre, run from the files in `folder`.
async fn start(gnani: &MockServer, folder: &TempDir) -> (Running, Client) {
    let one = format!("\"env:{}\"", GNANI.0);
    let text = format!(
        "{}[voices.aliases.me]\n\"{CLONED}\" = \"Asha\"\n\"{TIMBRE}\" = \"Avinash\"\n\n\
         [chains.mine]\nkind = \"tts\"\ndeadline_ms = 20000\ndefault_voice = \"me\"\n\n\
         [[chains.mine.steps]]\ntargets = [\"{CLONED}\", \"{TIMBRE}\"]\n",
        head(&["gnani"]).replace(&one, &format!("{one}, \"env:ZQ_SECOND\""))
    );
    let config = folder.path().join("config.toml");
    std::fs::write(&config, &text).unwrap();
    let store = speakmux_store::Store::open(&folder.path().join("speakmux.db")).unwrap();
    let opened = Admin::open(store, false, Some(config)).unwrap();
    let file = ConfigFile {
        text: &text,
        name: "config.toml",
    };
    let secrets = env(&[GNANI, ("ZQ_SECOND", "zq-second-key"), (KEY_VARIABLE, KEY)]);
    let state = check(file, &secrets)
        .unwrap()
        .with_providers(|providers| {
            let keys = vec![gnani_at(gnani), gnani_at(gnani)];
            providers.with("gnani", Strategy::Ordered, keys)
        })
        .with_admin(opened.admin)
        .ready()
        .await
        .unwrap();
    let gateway = Running::serve(&state, app(state.clone())).await;
    let browser = browser();
    let (at, body) = match opened.setup_code {
        Some(code) => ("setup", json!({ "code": code, "password": PASSWORD })),
        None => ("sign-in", json!({ "password": PASSWORD })),
    };
    let signed_in = browser
        .post(gateway.url(&format!("/admin/api/{at}")))
        .json(&body)
        .send()
        .await;
    assert_eq!(signed_in.unwrap().status(), 204);
    (gateway, browser)
}

/// Asks for a voice of `clip` with `fields`.
async fn make(
    (gateway, browser): (&Running, &Client),
    clip: Vec<u8>,
    name: &str,
    fields: &[(&str, &str)],
) -> reqwest::Response {
    let form = Form::new().part("file", file(clip, Some(name), None));
    let request = browser.post(gateway.url(VOICES));
    let request = request.multipart(with_fields(form, fields));
    request.send().await.unwrap()
}

async fn listed((gateway, browser): (&Running, &Client)) -> Value {
    let answer = browser.get(gateway.url(VOICES)).send().await.unwrap();
    assert_eq!(answer.status(), 200);
    answer.json().await.unwrap()
}

const ASHA: &[(&str, &str)] = &[("name", " Asha "), ("speaker_agreed", "true")];

#[tokio::test]
async fn a_voice_is_made_spoken_with_and_deleted() {
    let (log, _guard) = capture();
    let (gnani, folder) = (gnani(1).await, tempfile::tempdir().unwrap());
    let (gateway, browser) = start(&gnani, &folder).await;
    let page = (&gateway, &browser);
    let before = listed(page).await;
    assert_eq!(
        before,
        json!({ "voices": [], "services": [{
            "name": "gnani", "model": CLONED, "min_seconds": 5, "max_seconds": 30,
            "formats": ["wav", "mp3"],
        }] })
    );

    let made = make(page, wav(6 * SECOND), "asha.wav", ASHA).await;
    assert_eq!(made.status(), 201);
    let made: Value = made.json().await.unwrap();
    assert_eq!(made["name"], "Asha");
    assert_eq!(made["model"], CLONED);
    assert_eq!(received_at(&gnani, MAKE).await.len(), 2, "the second key");
    let list = listed(page).await;
    assert_eq!(list["voices"], json!([made]));
    assert!(!list.to_string().contains(PRINT));
    let again = make(page, wav(6 * SECOND), "asha.wav", ASHA).await;
    error_answer(again, 409, "name_taken").await;
    assert_eq!(received_at(&gnani, MAKE).await.len(), 2, "not asked again");

    // A start later, it is still there.
    gateway.stop().await.unwrap();
    let (gateway, browser) = start(&gnani, &folder).await;
    let page = (&gateway, &browser);
    let voices = voices_of(&gateway, CLONED).await;
    assert_eq!(
        voices["data"],
        json!([{ "id": "Asha", "name": "Asha", "languages": [] }])
    );
    let voices = voices_of(&gateway, "mine").await;
    assert_eq!(voices["data"][0]["voices"][0]["id"], "Asha");

    let direct = json!({ "model": CLONED, "voice": "Asha", "input": "Hello." });
    assert_eq!(say(&gateway, &direct).await.status(), 200);
    let routed = json!({ "model": "mine", "input": "Hello." });
    let spoken = say(&gateway, &routed).await;
    answered(&spoken, CLONED, &format!("{CLONED} ok"));
    for request in received_at(&gnani, SPEAK).await {
        assert_eq!(json_of(&request)["speaker_embedding"], embedding());
    }

    let gone = browser.delete(gateway.url(&format!("{VOICES}/{}", made["id"])));
    assert_eq!(gone.send().await.unwrap().status(), 204);
    let gone = browser.delete(gateway.url(&format!("{VOICES}/{}", made["id"])));
    error_answer(gone.send().await.unwrap(), 404, "not_found").await;
    assert_eq!(listed(page).await["voices"], json!([]));
    let refused = say(&gateway, &direct).await;
    let refused = error_answer(refused, 400, "unsupported_capability").await;
    assert_eq!(refused["error"]["param"], "voice");
    let spoken = say(&gateway, &routed).await;
    assert_eq!(spoken.status(), 200, "the chain goes on to Timbre");
    gateway.stop().await.unwrap();
    holds_none(&log.lines().join("\n"), &[PRINT.to_owned()], "the log");
}

#[tokio::test]
async fn nothing_is_sent_before_everything_is_right() {
    let (_log, _guard) = capture();
    let (gnani, folder) = (gnani(0).await, tempfile::tempdir().unwrap());
    let (gateway, browser) = start(&gnani, &folder).await;
    let page = (&gateway, &browser);
    let good = || wav(6 * SECOND);
    let with = |service| {
        let mut fields = ASHA.to_vec();
        fields.push(("service", service));
        fields
    };

    for (clip, file, fields, status, code) in [
        (
            good(),
            "a.wav",
            vec![("name", "Asha")],
            409,
            "speaker_not_agreed",
        ),
        (
            good(),
            "a.wav",
            vec![("name", "Asha"), ("speaker_agreed", "false")],
            409,
            "speaker_not_agreed",
        ),
        (
            good(),
            "a.wav",
            vec![("speaker_agreed", "true")],
            400,
            "invalid_name",
        ),
        (good(), "a.wav", with("other"), 422, "no_cloning"),
        (good(), "a.flac", with("gnani"), 400, "unsupported_format"),
        (good(), "a", ASHA.to_vec(), 400, "unsupported_format"),
        (wav(2 * SECOND), "a.wav", ASHA.to_vec(), 400, "clip_length"),
        (wav(4), "a.wav", ASHA.to_vec(), 400, "clip_length"),
        (b"RIFF".to_vec(), "a.wav", ASHA.to_vec(), 400, "clip_length"),
        (Vec::new(), "a.wav", ASHA.to_vec(), 400, "invalid_request"),
        (
            vec![0; 1_100_000],
            "a.wav",
            ASHA.to_vec(),
            413,
            "input_too_large",
        ),
    ] {
        error_answer(make(page, clip, file, &fields).await, status, code).await;
    }
    let stranger = server_common::client();
    let answer = make((&gateway, &stranger), good(), "a.wav", ASHA).await;
    assert!(answer.status().is_client_error());
    assert!(received_at(&gnani, MAKE).await.is_empty());
    assert_eq!(listed(page).await["voices"], json!([]));
    gateway.stop().await.unwrap();
}

#[tokio::test]
async fn a_refusal_of_every_key_is_told_and_keeps_nothing() {
    let (_log, _guard) = capture();
    let (gnani, folder) = (gnani(2).await, tempfile::tempdir().unwrap());
    let (gateway, browser) = start(&gnani, &folder).await;
    let page = (&gateway, &browser);
    let answer = make(page, wav(6 * SECOND), "a.wav", ASHA).await;
    let answer = error_answer(answer, 502, "cloning_failed").await;
    assert_eq!(answer["error"]["message"], "gnani: This key may not clone.");
    assert_eq!(listed(page).await["voices"], json!([]));
    gateway.stop().await.unwrap();
}

/// Without an admin API there are no cloned voices, and the model refuses
/// any name.
#[tokio::test]
async fn without_an_admin_there_is_no_cloned_voice() {
    let (_log, _guard) = capture();
    let (gnani, groq) = (gnani(0).await, groq(true).await);
    let served = vec![("groq", groq_at(&groq)), ("gnani", gnani_at(&gnani))];
    let gateway = gateway(&head(&["groq", "gnani"]), served).await;
    let request = json!({ "model": CLONED, "voice": "Asha", "input": "Hello." });
    error_answer(say(&gateway, &request).await, 400, "unsupported_capability").await;
    assert!(received_at(&gnani, SPEAK).await.is_empty());
    gateway.stop().await.unwrap();
}
