//! The server starts only with a configuration it can serve, answers
//! `/health` without a key, answers what it cannot route in the OpenAI
//! error shape, and stops when it is told to, letting requests in progress
//! finish.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::routing::get;
use bytes::Bytes;
use serde_json::{Value, json};
use server_common::{KEY, KEY_VARIABLE, Running, client, config, env, error_answer, state};
use speakmux_core::config::{ChainKind, Strategy};
use speakmux_core::routing::chain::Provider;
use speakmux_core::speech::{ProviderError, Speech, TtsProvider, TtsRequest, Voice};
use speakmux_server::{ConfigFile, app, check, serve, serve_checked};
use tokio::sync::Notify;

fn bearer() -> String {
    format!("Bearer {KEY}")
}

#[tokio::test]
async fn health_answers_without_a_key() {
    let server = Running::start(&config("")).await;

    let response = client().get(server.url("/health")).send().await.unwrap();

    assert_eq!(response.status().as_u16(), 200);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body, json!({ "status": "ok" }));
    server.stop().await.unwrap();
}

#[tokio::test]
async fn a_body_over_the_limit_is_refused_before_it_is_read() {
    let server = Running::start(&config("")).await;
    let post = |length: usize| {
        client()
            .post(server.url("/v1/zq-nothing"))
            .header("authorization", bearer())
            .body(vec![b'x'; length])
            .send()
    };

    let response = post(1025).await.unwrap();
    let body = error_answer(response, 413, "input_too_large").await;
    assert_eq!(body["error"]["type"], "invalid_request_error");

    // At the limit the body is let through, to a path that does not exist.
    error_answer(post(1024).await.unwrap(), 404, "not_found").await;
    server.stop().await.unwrap();
}

#[tokio::test]
async fn an_unknown_path_and_a_wrong_method_answer_in_the_openai_shape() {
    let server = Running::start(&config("")).await;

    let unknown = client()
        .get(server.url("/v2/zq-path"))
        .header("authorization", bearer())
        .send()
        .await
        .unwrap();
    let body = error_answer(unknown, 404, "not_found").await;
    assert_eq!(body["error"]["type"], "invalid_request_error");
    assert!(!body.to_string().contains("zq-path"), "{body}");

    let wrong = client().post(server.url("/health")).send().await.unwrap();
    let body = error_answer(wrong, 405, "method_not_allowed").await;
    assert_eq!(body["error"]["type"], "invalid_request_error");
    server.stop().await.unwrap();
}

/// `serve` binds the address of the configuration, here a port the system
/// chooses, and returns once the shutdown future has completed.
#[tokio::test]
async fn serve_stops_when_the_shutdown_future_completes() {
    let text = config("");
    let file = ConfigFile {
        text: &text,
        name: "config.toml",
    };

    let served = tokio::time::timeout(Duration::from_secs(10), serve(file, &env(&[]), async {}))
        .await
        .unwrap();

    served.unwrap();
}

/// A request in progress when the server is told to stop is answered; a
/// connection made after that is refused, and the server then stops.
#[tokio::test]
async fn shutting_down_lets_a_request_in_progress_finish_and_takes_no_new_one() {
    let state = state(&config(""), &env(&[])).await;
    let (started, release) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    let slow = {
        let (started, release) = (Arc::clone(&started), Arc::clone(&release));
        get(move || async move {
            started.notify_one();
            release.notified().await;
            "done"
        })
    };
    let mut server = Running::serve(&state, app(state.clone()).route("/slow", slow)).await;
    let in_progress = tokio::spawn(client().get(server.url("/slow")).send());
    started.notified().await;

    server.shut_down();
    let mut refused = false;
    for _ in 0..100 {
        match tokio::net::TcpStream::connect(server.addr).await {
            Ok(_) => tokio::time::sleep(Duration::from_millis(20)).await,
            Err(_) => {
                refused = true;
                break;
            }
        }
    }
    assert!(refused, "a new connection was still taken");

    release.notify_one();
    let response = in_progress.await.unwrap().unwrap();
    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(response.text().await.unwrap(), "done");
    tokio::time::timeout(Duration::from_secs(10), server.stop())
        .await
        .unwrap()
        .unwrap();
}

/// Every chain and every direct model is built at start.
#[tokio::test]
async fn every_chain_and_direct_chain_is_built_at_start() {
    let text = config(
        "[providers.local]\nkind = \"openai_compatible\"\nbase_url = \"http://127.0.0.1:1/v1\"\n\
         credentials = [\"env:ZQ_PROVIDER_KEY\"]\nstt_models = [\"m\"]\n\
         [chains.listen]\nkind = \"stt\"\ndeadline_ms = 1000\n\
         [[chains.listen.steps]]\ntargets = [\"local/m\"]\n",
    );

    let state = state(&text, &env(&[("ZQ_PROVIDER_KEY", "zq-provider-secret")])).await;

    assert_eq!(
        state.chain("listen").map(|chain| chain.kind()),
        Some(ChainKind::Stt)
    );
    assert!(
        state
            .direct("local/m")
            .and_then(|direct| direct.get(ChainKind::Stt))
            .is_some()
    );
    assert!(state.chain("local/m").is_none() && state.direct("listen").is_none());
}

async fn refusal(text: &str, env: &std::collections::BTreeMap<String, String>) -> String {
    let file = ConfigFile {
        text,
        name: "config.toml",
    };
    let error = serve(file, env, std::future::pending()).await.unwrap_err();
    error.to_string()
}

/// A gateway key whose variable is not set stops the server before it
/// starts; the message names the variable and holds no value.
#[tokio::test]
async fn an_unset_gateway_key_variable_refuses_to_start() {
    let text = config(
        "[providers.local]\nkind = \"openai_compatible\"\nbase_url = \"http://127.0.0.1:1/v1\"\n\
         credentials = [\"env:ZQ_PROVIDER_KEY\"]\n",
    );
    let mut env = env(&[("ZQ_PROVIDER_KEY", "zq-provider-secret")]);
    env.remove(KEY_VARIABLE);

    let message = refusal(&text, &env).await;

    assert!(message.starts_with("config.toml:6:"), "{message}");
    assert!(message.contains(KEY_VARIABLE), "{message}");
    assert!(!message.contains("zq-"), "{message}");
}

/// A name in `stt_models` or `tts_models` that the kind does not have is
/// reported where it is written, in the order of the file.
#[tokio::test]
async fn an_unknown_model_of_an_entry_is_reported_where_it_is_written() {
    let text = "[providers.groq]\ncredentials = [\"env:ZQ_PROVIDER_KEY\"]\n\
                tts_models = [\"zq-speaker\"]\nstt_models = [\"whisper-large-v3\", \"zq-listener\"]\n\n\
                [server]\nlisten = \"127.0.0.1:0\"\n\n[server.auth]\nenabled = false\n";

    let message = refusal(text, &env(&[("ZQ_PROVIDER_KEY", "zq-value")])).await;

    let lines: Vec<&str> = message.lines().collect();
    assert_eq!(lines.len(), 2, "{message}");
    assert!(
        lines[0].starts_with("config.toml:3:15: provider `groq`: model `zq-speaker`"),
        "{message}"
    );
    assert!(
        lines[1].starts_with("config.toml:4:35: provider `groq`: model `zq-listener`"),
        "{message}"
    );
}

/// A configuration error, and a provider the registry cannot build, each
/// stop the server before it starts, printed as `check-config` prints them.
#[tokio::test]
async fn a_configuration_the_server_cannot_serve_refuses_to_start() {
    let too_small = "[server]\nlisten = \"127.0.0.1:0\"\nmax_request_bytes = 1\n";
    let message = refusal(too_small, &env(&[])).await;
    assert!(message.starts_with("config.toml:3:"), "{message}");
    assert!(message.contains("max_request_bytes"), "{message}");

    let unknown_kind = config(
        "[providers.far]\nkind = \"zq-unknown-kind\"\ncredentials = [\"env:ZQ_PROVIDER_KEY\"]\n",
    );
    let message = refusal(&unknown_kind, &env(&[("ZQ_PROVIDER_KEY", "zq-value")])).await;
    assert!(message.starts_with("config.toml: "), "{message}");
    assert!(message.contains("far"), "{message}");
    assert!(!message.contains("zq-value"), "{message}");
}

/// A text-to-speech provider whose voice list never comes.
struct Silent;

#[async_trait]
impl TtsProvider for Silent {
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        Ok(Speech {
            provider_requests: Vec::new(),
            audio: Bytes::from_static(b"spoken"),
            format: request.format,
            ignored: Vec::new(),
            tokens: None,
        })
    }

    async fn voices(&self, _model: &str) -> Result<Vec<Voice>, ProviderError> {
        std::future::pending().await
    }
}

/// The address is bound before the voices are asked for: a port that is
/// taken is reported at once, in the shape of every start-up problem, even
/// while a voice lookup would wait a minute.
#[tokio::test]
async fn a_port_in_use_is_reported_before_any_voice_is_asked_for() {
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let text = format!(
        "[server]\nlisten = \"127.0.0.1:{port}\"\ndirect_deadline_ms = 60000\n\n\
         [server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n\
         [providers.speaker]\nkind = \"openai_compatible\"\nbase_url = \"http://127.0.0.1:1/v1\"\n\
         credentials = [\"env:ZQ_PROVIDER_KEY\"]\ntts_models = [\"v\"]\n\n\
         [chains.speak]\nkind = \"tts\"\ndeadline_ms = 1000\n\n\
         [[chains.speak.steps]]\ntargets = [\"speaker/v\"]\n"
    );
    let file = ConfigFile {
        text: &text,
        name: "config.toml",
    };
    let silent = Provider {
        stt: None,
        tts: Some(Arc::new(Silent)),
    };
    let checked = check(file, &env(&[("ZQ_PROVIDER_KEY", "zq-provider-secret")]))
        .unwrap()
        .with_providers(|providers| providers.with("speaker", Strategy::Ordered, vec![silent]));

    let started = serve_checked(checked, std::future::pending());
    let error = tokio::time::timeout(Duration::from_secs(5), started)
        .await
        .expect("start-up waited for the voices before binding")
        .unwrap_err();

    let message = error.to_string();
    assert!(
        message.starts_with(&format!(
            "config.toml: the server could not listen on `127.0.0.1:{port}`"
        )),
        "{message}"
    );
    assert!(
        message.ends_with(
            "; another program may use the address: stop it, or change `listen` in `[server]`"
        ),
        "{message}"
    );
    assert_eq!(message.lines().count(), 1, "{message}");
    drop(taken);
}
