//! The speech models of this computer in the admin API: listed, downloaded
//! after a yes to their licence, and removed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::future::pending;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bzip2::Compression;
use bzip2::write::BzEncoder;
use reqwest::Method;
use reqwest::multipart::{Form, Part};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use speakmux_core::config::ProcessEnv;
use speakmux_core::testkit::{PROXIED_HOST, ProxyScheme, ProxyServer};
use speakmux_local::Library;
use speakmux_local::downloads::{Catalogue, Patience};
use speakmux_local::models::{Download, License, MODELS, Model, ModelFile, Side, Source};
use speakmux_local::shelf::Shelf;
use speakmux_local::testkit::{SMALL_MODELS, StandIn, put};
use speakmux_local::wire::{Answer, Ask};
use speakmux_server::admin::{Admin, LocalModels};
use speakmux_server::{ConfigFile, Inside, app, check, run};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A WAV file of a tenth of a second.
const WAV: &[u8] = &wav();

const LIBRARY: Library = Library {
    sherpa_onnx: "0.0.0",
    onnx_runtime: "0.0.0",
};

const fn wav() -> [u8; 44 + 3200] {
    let mut file = [0; 44 + 3200];
    let head = *b"RIFF\xa4\x0c\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\x3e\0\0\0\x7d\0\0\x02\0\x10\0data\x80\x0c\0\0";
    let mut at = 0;
    while at < head.len() {
        file[at] = head[at];
        at += 1;
    }
    file
}

/// The admin API with `local_models`, for the settings `text` in `folder`.
async fn api(folder: &Path, text: &str, local_models: LocalModels) -> Inside {
    let config = folder.join("config.toml");
    std::fs::write(&config, text).unwrap();
    let store = speakmux_store::Store::open(&folder.join("speakmux.db")).unwrap();
    let opened = Admin::open_with(store, false, Some(config), local_models).unwrap();
    let file = ConfigFile {
        text,
        name: "config.toml",
    };
    let checked = check(file, &ProcessEnv).unwrap();
    Inside::open(checked, opened.admin, Arc::new(ProcessEnv), false)
        .await
        .unwrap()
}

async fn call(api: &Inside, method: Method, path: &str, body: Option<Value>) -> (u16, Value) {
    let body = body.map(|body| body.to_string().into_bytes());
    let (status, answer) = api.call(method, path, body).await;
    (
        status.as_u16(),
        serde_json::from_slice(&answer).unwrap_or_default(),
    )
}

/// The one model of `api`.
async fn model(api: &Inside) -> Value {
    let (status, list) = call(api, Method::GET, "/local-models", None).await;
    assert_eq!(status, 200);
    list["models"][0].clone()
}

/// An archive with one file of a model, and that model.
fn small() -> (Vec<u8>, &'static [Model]) {
    let mut tar = tar::Builder::new(BzEncoder::new(Vec::new(), Compression::fast()));
    let mut header = tar::Header::new_ustar();
    header.set_size(5);
    header.set_mode(0o644);
    tar.append_data(&mut header, "packed/tokens.txt", b"a b c".as_slice())
        .unwrap();
    let archive = tar.into_inner().unwrap().finish().unwrap();
    let sum = Sha256::digest(&archive);
    let sum: String = sum.iter().map(|byte| format!("{byte:02x}")).collect();
    let model = Model {
        name: "small",
        title: "A small model",
        side: Side::Tts,
        about: "For tests.",
        memory_bytes: Some(7),
        license: License {
            name: "MIT",
            url: "https://example.com/",
            about: "Anything goes.",
        },
        source: Source::Archive(Download {
            from: "models/small.tar.bz2",
            bytes: archive.len() as u64,
            sha256: Box::leak(sum.into_boxed_str()),
        }),
        files: &[ModelFile {
            packed: "packed/tokens.txt",
            name: "tokens.txt",
            bytes: 5,
        }],
    };
    (archive, Box::leak(Box::new([model])))
}

#[tokio::test]
async fn a_model_is_downloaded_after_a_yes_to_its_licence_and_removed() {
    let (archive, models) = small();
    let size = archive.len();
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/models/small.tar.bz2"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(archive))
        .expect(1)
        .mount(&server)
        .await;
    let catalogue = Catalogue {
        models,
        releases: server.uri().into(),
        patience: Patience::default(),
    };
    let folder = tempfile::tempdir().unwrap();
    let text = "[local]\nmodels_dir = \"speech\"\n";
    let api = api(
        folder.path(),
        text,
        LocalModels::new(catalogue, Some(LIBRARY)),
    )
    .await;

    assert_eq!(
        model(&api).await,
        json!({
            "name": "small",
            "title": "A small model",
            "side": "tts",
            "about": "For tests.",
            "license": { "name": "MIT", "url": "https://example.com/", "about": "Anything goes." },
            "download_bytes": size,
            "disk_bytes": 5,
            "memory_bytes": 7,
            "state": "absent",
            "received_bytes": 0,
            "problem": null,
        })
    );

    let start = "/local-models/small/download";
    let (status, answer) = call(&api, Method::POST, start, Some(json!({ "license": "" }))).await;
    assert_eq!(
        (status, &answer["error"]["code"]),
        (409, &json!("license_not_agreed"))
    );
    let (status, answer) = call(&api, Method::POST, start, None).await;
    assert_eq!(
        (status, &answer["error"]["code"]),
        (400, &json!("invalid_request"))
    );
    assert_eq!(model(&api).await["state"], "absent");

    let yes = json!({ "license": "MIT" });
    let (status, _) = call(&api, Method::POST, start, Some(yes.clone())).await;
    assert_eq!(status, 202);
    let mut now = model(&api).await;
    while !["ready", "failed"].contains(&now["state"].as_str().unwrap()) {
        tokio::time::sleep(Duration::from_millis(5)).await;
        now = model(&api).await;
    }
    assert_eq!(
        (&now["state"], &now["problem"]),
        (&json!("ready"), &Value::Null)
    );
    let place = folder.path().join("speech/small/tokens.txt");
    assert_eq!(std::fs::read(&place).unwrap(), b"a b c");
    // It is there, so another yes fetches nothing.
    assert_eq!(call(&api, Method::POST, start, Some(yes)).await.0, 202);
    assert_eq!(model(&api).await["state"], "ready");

    for _ in 0..2 {
        let (status, _) = call(&api, Method::DELETE, "/local-models/small", None).await;
        assert_eq!(status, 204);
    }
    assert!(!place.exists());
    assert_eq!(model(&api).await["state"], "absent");
}

#[tokio::test]
async fn a_download_goes_through_the_proxy_of_the_network() {
    let (archive, models) = small();
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(archive))
        .mount(&server)
        .await;
    let address = server.uri().parse().unwrap();
    let proxy = ProxyServer::start(ProxyScheme::Http, &address, None).await;
    // A host that only the proxy can find.
    let catalogue = Catalogue {
        models,
        releases: format!("http://{PROXIED_HOST}").into(),
        patience: Patience::default(),
    };
    let folder = tempfile::tempdir().unwrap();
    let text = format!(
        "[proxies.office]\nurl = \"{}\"\n\n[network]\nproxy = \"office\"\n",
        proxy.url()
    );
    let local_models = LocalModels::new(catalogue, Some(LIBRARY));
    let api = api(folder.path(), &text, local_models).await;
    let yes = Some(json!({ "license": "MIT" }));
    call(&api, Method::POST, "/local-models/small/download", yes).await;
    let mut now = model(&api).await;
    while !["ready", "failed"].contains(&now["state"].as_str().unwrap()) {
        tokio::time::sleep(Duration::from_millis(5)).await;
        now = model(&api).await;
    }
    assert_eq!(now["state"], "ready", "{now}");
    assert!(
        proxy.asked()[0].starts_with(PROXIED_HOST),
        "{:?}",
        proxy.asked()
    );
}

/// A gateway writes a recording down with a model on this computer: from the
/// settings and the files to the answer, with a stand-in for the process.
#[tokio::test]
async fn a_recording_is_written_down_by_a_model_on_this_computer() {
    let folder = tempfile::tempdir().unwrap();
    let config = folder.path().join("config.toml");
    let text = "[server.auth]\nenabled = false\n\n[providers.local]\n";
    std::fs::write(&config, text).unwrap();
    let store = speakmux_store::Store::open(&folder.path().join("speakmux.db")).unwrap();
    let running = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&running);
    let hears = move |ask: &Ask, recording: &[u8]| {
        counted.fetch_add(1, Ordering::SeqCst);
        assert_eq!(recording, WAV);
        let Ask::Hear { language } = ask else {
            return None;
        };
        Some(Answer::Heard {
            text: "good morning".to_owned(),
            language: language.clone(),
            seconds: 1.0,
        })
    };
    let catalogue = Catalogue {
        models: SMALL_MODELS,
        ..Catalogue::default()
    };
    let local_models = LocalModels::new(catalogue, Some(LIBRARY)).run_by(StandIn(hears));
    let admin = Admin::open_with(store, false, Some(config), local_models).unwrap();
    let file = ConfigFile {
        text,
        name: "config.toml",
    };
    let checked = check(file, &ProcessEnv).unwrap().with_admin(admin.admin);
    let state = checked.ready().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        run(listener, app(state.clone()), state.server(), pending()).await;
    });

    let ask = |model: &'static str, language: &'static str| async move {
        let clip = Part::bytes(WAV).file_name("clip.wav");
        let form = Form::new()
            .part("file", clip)
            .text("model", model)
            .text("language", language);
        let url = format!("http://{address}/v1/audio/transcriptions");
        let sent = reqwest::Client::new().post(url).multipart(form).send();
        let answer = sent.await.unwrap();
        let status = answer.status().as_u16();
        (status, answer.json::<Value>().await.unwrap())
    };

    let (status, answer) = ask("local/whisper-turbo", "en").await;
    assert_eq!(
        (status, &answer["error"]["code"]),
        (502, &json!("provider_error"))
    );
    let message = answer["error"]["message"].as_str().unwrap();
    assert!(message.contains("`speakmux model get`"), "{message}");

    // It is used as soon as it is there: many refusals set no target aside.
    for _ in 0..10 {
        assert_eq!(ask("local/whisper-turbo", "en").await.0, 502);
    }
    put(&Shelf::new(folder.path().join("models")), "whisper-turbo").unwrap();
    let heard = ask("local/whisper-turbo", "en").await;
    assert_eq!(heard, (200, json!({ "text": "good morning" })));
    let (status, answer) = ask("local/whisper-turbo", "gu").await;
    assert_eq!(
        (status, &answer["error"]["code"]),
        (400, &json!("unsupported_language"))
    );
    assert_eq!(running.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_failed_download_says_why() {
    let (_, models) = small();
    let server = MockServer::start().await;
    let catalogue = Catalogue {
        models,
        releases: server.uri().into(),
        patience: Patience::default(),
    };
    let folder = tempfile::tempdir().unwrap();
    let api = api(
        folder.path(),
        "",
        LocalModels::new(catalogue, Some(LIBRARY)),
    )
    .await;
    let yes = Some(json!({ "license": "MIT" }));
    call(&api, Method::POST, "/local-models/small/download", yes).await;
    let mut now = model(&api).await;
    while now["state"] != "failed" {
        tokio::time::sleep(Duration::from_millis(5)).await;
        now = model(&api).await;
    }
    assert_eq!(
        now["problem"],
        "the server refused the download with status 404"
    );
}

#[tokio::test]
async fn without_the_speech_library_models_are_shown_and_not_downloaded() {
    let folder = tempfile::tempdir().unwrap();
    let local_models = LocalModels::new(Catalogue::default(), None);
    let api = api(folder.path(), "", local_models).await;

    let (_, list) = call(&api, Method::GET, "/local-models", None).await;
    assert_eq!(list["built_in"], false);
    assert_eq!(
        list["folder"],
        folder.path().join("models").display().to_string()
    );
    assert!(list["free_bytes"].as_u64().unwrap() > 0);
    let names: Vec<&str> = MODELS.iter().map(|model| model.name).collect();
    let shown = list["models"].as_array().unwrap();
    let shown: Vec<_> = shown.iter().map(|model| &model["name"]).collect();
    assert_eq!(shown, names);

    let yes = json!({ "license": "MIT" });
    for (name, status, code) in [
        ("whisper-turbo", 409, "no_local_speech"),
        ("whisper-huge", 404, "not_found"),
        ("..", 404, "not_found"),
    ] {
        let path = format!("/local-models/{name}/download");
        let (found, answer) = call(&api, Method::POST, &path, Some(yes.clone())).await;
        assert_eq!(
            (found, &answer["error"]["code"]),
            (status, &json!(code)),
            "{name}"
        );
    }
    assert!(!folder.path().join("models").exists());
}
