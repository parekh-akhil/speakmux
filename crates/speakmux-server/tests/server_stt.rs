//! `POST /v1/audio/transcriptions` through the running server, to
//! providers that replay Groq's recordings: the answers in OpenAI's shapes,
//! the fields passed on, the models a request may name, and the headers
//! that say how it was routed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;

use serde_json::{Value, json};
use server_common::{Running, error_answer};
use server_replay::{
    PROVIDER_KEY, STT_MODEL, form, gateway, has_field, header, post, recording, replaying,
    replaying_when, secrets, sent, start,
};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const WEATHER: &str = " What is the weather in Mumbai today?";

#[tokio::test]
async fn a_chain_answers_in_the_json_shape_with_the_routing_headers() {
    let provider = replaying("stt_sync").await;
    let gateway = start(&provider).await;

    let response = post(&gateway, form(&[("model", "listen")])).await;

    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(
        header(&response, "x-speakmux-attempts").as_deref(),
        Some("local/whisper-large-v3 ok")
    );
    assert_eq!(
        header(&response, "x-speakmux-provider").as_deref(),
        Some("local")
    );
    assert_eq!(
        header(&response, "x-speakmux-model").as_deref(),
        Some(STT_MODEL)
    );
    let latency = header(&response, "x-speakmux-latency-ms").unwrap();
    assert!(latency.parse::<u64>().is_ok(), "{latency}");
    let body: Value = response.json().await.unwrap();
    assert_eq!(body, json!({ "text": WEATHER }));
    let bodies = sent(&provider).await;
    assert_eq!(bodies.len(), 1);
    assert!(has_field(&bodies[0], "model", STT_MODEL));
    assert!(has_field(&bodies[0], "response_format", "json"));
    assert!(!bodies[0].contains("name=\"language\""));
    gateway.stop().await.unwrap();
}

#[tokio::test]
async fn text_is_answered_as_plain_text() {
    let provider = replaying("stt_sync").await;
    let gateway = start(&provider).await;

    let response = post(
        &gateway,
        form(&[("model", "listen"), ("response_format", "text")]),
    )
    .await;

    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(
        header(&response, "content-type").as_deref(),
        Some("text/plain; charset=utf-8")
    );
    assert_eq!(response.text().await.unwrap(), WEATHER);
    gateway.stop().await.unwrap();
}

#[tokio::test]
async fn verbose_json_has_the_language_duration_and_segments() {
    let provider = replaying("stt_verbose").await;
    let gateway = start(&provider).await;

    let response = post(
        &gateway,
        form(&[("model", "listen"), ("response_format", "verbose_json")]),
    )
    .await;

    assert_eq!(response.status().as_u16(), 200);
    let body: Value = response.json().await.unwrap();
    let recorded: Value = serde_json::from_slice(&recording("stt_verbose").body).unwrap();
    let segment = &recorded["segments"][0];
    assert_eq!(
        body,
        json!({
            "task": "transcribe",
            "language": "english",
            "duration": recorded["duration"],
            "text": recorded["text"],
            "segments": [{
                "id": 0,
                "seek": segment["seek"],
                "start": segment["start"].as_f64(),
                "end": segment["end"].as_f64(),
                "text": segment["text"],
                "tokens": segment["tokens"],
                "temperature": segment["temperature"].as_f64(),
                "avg_logprob": segment["avg_logprob"],
                "compression_ratio": segment["compression_ratio"],
                "no_speech_prob": segment["no_speech_prob"],
            }],
        })
    );
    let bodies = sent(&provider).await;
    assert!(has_field(&bodies[0], "response_format", "verbose_json"));
    assert!(!bodies[0].contains("timestamp_granularities"));
    gateway.stop().await.unwrap();
}

/// What the provider did not send is `null`, never made up, and a
/// language the provider wrote as a code is passed on as written.
#[tokio::test]
async fn verbose_json_writes_null_for_what_the_provider_did_not_send() {
    let provider = MockServer::start().await;
    let body = json!({
        "text": "hello",
        "language": "en",
        "segments": [{ "start": 0.0, "end": 1.0, "text": "hello" }],
    });
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(&provider)
        .await;
    let gateway = start(&provider).await;

    let response = post(
        &gateway,
        form(&[("model", "listen"), ("response_format", "verbose_json")]),
    )
    .await;

    let body: Value = response.json().await.unwrap();
    assert_eq!(
        body,
        json!({
            "task": "transcribe",
            "language": "en",
            "duration": null,
            "text": "hello",
            "segments": [{
                "id": 0, "seek": null, "start": 0.0, "end": 1.0, "text": "hello",
                "tokens": null, "temperature": null, "avg_logprob": null,
                "compression_ratio": null, "no_speech_prob": null,
            }],
        })
    );
    gateway.stop().await.unwrap();
}

/// `word` gives the words; `segment` beside it gives the segments too.
#[tokio::test]
async fn word_timestamps_are_given_when_asked_for() {
    let provider = replaying("stt_word_timestamps").await;
    let gateway = start(&provider).await;
    let recorded: Value = serde_json::from_slice(&recording("stt_word_timestamps").body).unwrap();
    let words = recorded["words"].as_array().unwrap();
    let ask = |granularities: &'static [&'static str]| {
        let mut fields = vec![("model", "listen"), ("response_format", "verbose_json")];
        fields.extend(
            granularities
                .iter()
                .map(|value| ("timestamp_granularities[]", *value)),
        );
        post(&gateway, form(&fields))
    };

    let only_words: Value = ask(&["word"]).await.json().await.unwrap();
    let both: Value = ask(&["word", "segment"]).await.json().await.unwrap();

    assert_eq!(only_words["words"].as_array().unwrap().len(), words.len());
    assert_eq!(
        only_words["words"][0],
        json!({ "word": words[0]["word"], "start": words[0]["start"], "end": words[0]["end"] })
    );
    assert!(only_words.get("segments").is_none(), "{only_words}");
    assert!(
        both["words"].is_array() && both["segments"].is_array(),
        "{both}"
    );
    for body in sent(&provider).await {
        assert!(has_field(&body, "timestamp_granularities[]", "word"));
    }
    gateway.stop().await.unwrap();
}

#[tokio::test]
async fn language_and_prompt_are_passed_on() {
    let wanted = |request: &Request| {
        let body = String::from_utf8_lossy(&request.body);
        has_field(&body, "language", "hi") && has_field(&body, "prompt", "Priya Deshmukh")
    };
    let provider = replaying_when("stt_prompt", wanted).await;
    let gateway = start(&provider).await;

    let response = post(
        &gateway,
        form(&[
            ("model", "listen"),
            ("language", "hi"),
            ("prompt", "Priya Deshmukh"),
        ]),
    )
    .await;

    assert_eq!(response.status().as_u16(), 200);
    let body: Value = response.json().await.unwrap();
    assert!(body["text"].as_str().unwrap().contains("Priya Deshmukh"));
    gateway.stop().await.unwrap();
}

#[tokio::test]
async fn a_direct_provider_model_is_served() {
    let provider = replaying("stt_sync").await;
    let gateway = start(&provider).await;

    let response = post(&gateway, form(&[("model", "local/whisper-large-v3")])).await;

    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(
        header(&response, "x-speakmux-provider").as_deref(),
        Some("local")
    );
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["text"], WEATHER);
    gateway.stop().await.unwrap();
}

/// A text-to-speech chain is the wrong kind; any other name the gateway
/// does not serve for speech to text is not found, a text-to-speech model
/// of an entry included. No provider is called for any of them.
#[tokio::test]
async fn a_model_the_endpoint_does_not_serve_calls_nothing() {
    let provider = replaying("stt_sync").await;
    let gateway = start(&provider).await;

    let response = post(&gateway, form(&[("model", "speak")])).await;
    assert_eq!(
        header(&response, "x-speakmux-attempts").as_deref(),
        Some("")
    );
    let body = error_answer(response, 400, "chain_kind_mismatch").await;
    assert_eq!(body["error"]["param"], "model");

    for model in [
        "zq-nothing",
        "local/voice-model",
        "local/zq-model",
        "far/whisper-large-v3",
    ] {
        let response = post(&gateway, form(&[("model", model)])).await;
        assert!(header(&response, "x-speakmux-provider").is_none());
        let body = error_answer(response, 404, "model_not_found").await;
        assert_eq!(body["error"]["param"], "model");
        assert!(!body.to_string().contains("zq-"), "{body}");
    }
    assert!(sent(&provider).await.is_empty());
    gateway.stop().await.unwrap();
}

/// A provider that rejects its key is followed by the next target; the
/// headers name every attempt and the target that answered.
#[tokio::test]
async fn the_headers_name_each_attempt_and_the_target_that_answered() {
    let rejecting = replaying("error_auth").await;
    let working = replaying("stt_sync").await;
    let extra = format!(
        "[providers.first]\nkind = \"openai_compatible\"\nbase_url = \"{}/v1\"\n\
         credentials = [\"env:ZQ_LOCAL_KEY\"]\nstt_models = [\"{STT_MODEL}\"]\n\n\
         [chains.both]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
         [[chains.both.steps]]\ntargets = [\"first/{STT_MODEL}\", \"local/{STT_MODEL}\"]\n",
        rejecting.uri()
    );
    let text = gateway(&working.uri(), 1_048_576, &extra);
    let gateway = Running::start_with(&text, &secrets()).await;

    let response = post(&gateway, form(&[("model", "both")])).await;

    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(
        header(&response, "x-speakmux-attempts").as_deref(),
        Some("first/whisper-large-v3 provider_auth, local/whisper-large-v3 ok")
    );
    assert_eq!(
        header(&response, "x-speakmux-provider").as_deref(),
        Some("local")
    );
    gateway.stop().await.unwrap();
}

/// When every target fails the answer is an error in the OpenAI shape with
/// a fixed message, the attempts in its header and no provider named; the
/// provider's own text and the key are in neither.
#[tokio::test]
async fn an_error_answer_carries_the_attempts_and_nothing_of_the_provider() {
    let provider = replaying("error_auth").await;
    let gateway = start(&provider).await;

    let response = post(&gateway, form(&[("model", "listen")])).await;

    assert_eq!(
        header(&response, "x-speakmux-attempts").as_deref(),
        Some("local/whisper-large-v3 provider_auth")
    );
    for name in [
        "x-speakmux-provider",
        "x-speakmux-model",
        "x-speakmux-latency-ms",
    ] {
        assert!(header(&response, name).is_none(), "{name}");
    }
    let headers = format!("{:?}", response.headers());
    let body = error_answer(response, 502, "provider_auth").await;
    assert_eq!(body["error"]["type"], "api_error");
    let all = format!("{headers}{body}");
    for secret in ["Invalid API Key", PROVIDER_KEY, "127.0.0.1"] {
        assert!(!all.contains(secret), "{all}");
    }
    gateway.stop().await.unwrap();
}
