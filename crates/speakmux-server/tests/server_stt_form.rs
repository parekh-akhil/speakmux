//! The form of a transcription request: the audio format from the file
//! name or the content type, and every way a form can be wrong, each
//! answered with a 4xx in the OpenAI shape before any provider is called.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;

use reqwest::multipart::Form;
use serde_json::Value;
use server_common::{KEY, Running, client, error_answer};
use server_replay::{
    TRANSCRIPTIONS, chunked, clip, file, form, gateway, header, post, replaying, secrets, sent,
    start, with_fields,
};

/// A form with `part` as its `file` and the model `listen`.
fn form_with(part: reqwest::multipart::Part) -> Form {
    with_fields(Form::new().part("file", part), &[("model", "listen")])
}

/// The audio format comes from the file name's extension, in any case and
/// by every name the format has; without an extension the gateway knows,
/// from the content type. The provider is sent the clip under the
/// format's own name.
#[tokio::test]
async fn the_audio_format_comes_from_the_file_name_or_the_content_type() {
    let provider = replaying("stt_sync").await;
    let gateway = start(&provider).await;
    let cases = [
        (Some("clip.mpga"), None, "audio.mp3", "audio/mpeg"),
        (
            Some("clip.MPEG"),
            Some("audio/wav"),
            "audio.mp3",
            "audio/mpeg",
        ),
        (Some("talk.m4a"), None, "audio.m4a", "audio/mp4"),
        (Some("talk.mp4"), None, "audio.m4a", "audio/mp4"),
        (Some("CLIP.WAV"), None, "audio.wav", "audio/wav"),
        (Some("clip"), Some("audio/wav"), "audio.wav", "audio/wav"),
        (
            Some("clip.zq"),
            Some("Audio/Flac; x=1"),
            "audio.flac",
            "audio/flac",
        ),
        (None, Some("audio/ogg"), "audio.ogg", "audio/ogg"),
        (Some("clip"), Some("audio/x-wav"), "audio.wav", "audio/wav"),
        (None, Some("audio/vnd.wave"), "audio.wav", "audio/wav"),
        (None, Some("audio/mp3"), "audio.mp3", "audio/mpeg"),
        (None, Some("Audio/X-M4A"), "audio.m4a", "audio/mp4"),
        (None, Some("audio/x-flac"), "audio.flac", "audio/flac"),
    ];

    for (place, (name, mime, sent_name, sent_type)) in cases.into_iter().enumerate() {
        let response = post(&gateway, form_with(file(clip(), name, mime))).await;
        assert_eq!(response.status().as_u16(), 200, "{name:?} {mime:?}");
        let body = sent(&provider).await[place].to_ascii_lowercase();
        assert!(
            body.contains(&format!("filename=\"{sent_name}\"")),
            "{name:?}"
        );
        assert!(
            body.contains(&format!("content-type: {sent_type}")),
            "{name:?}"
        );
    }
    gateway.stop().await.unwrap();
}

#[tokio::test]
async fn an_audio_format_that_cannot_be_told_is_refused() {
    let provider = replaying("stt_sync").await;
    let gateway = start(&provider).await;
    let cases = [
        (Some("clip.zq"), Some("application/octet-stream")),
        (Some("clip.txt"), None),
        (Some("clip"), None),
        (None, None),
    ];

    for (name, mime) in cases {
        let response = post(&gateway, form_with(file(clip(), name, mime))).await;
        let body = error_answer(response, 400, "unsupported_format").await;
        assert_eq!(body["error"]["param"], "file", "{name:?} {mime:?}");
    }
    assert!(sent(&provider).await.is_empty());
    gateway.stop().await.unwrap();
}

/// Each wrong form gets 400 `invalid_request` naming the field at fault.
#[tokio::test]
async fn a_wrong_form_names_the_field_at_fault() {
    let provider = replaying("stt_sync").await;
    let gateway = start(&provider).await;
    let wav = || file(clip(), Some("clip.wav"), Some("audio/wav"));
    let cases: Vec<(Form, &str)> = vec![
        (with_fields(Form::new(), &[("model", "listen")]), "file"),
        (form_with(wav()).part("file", wav()), "file"),
        (form_with(file(Vec::new(), Some("clip.wav"), None)), "file"),
        (Form::new().part("file", wav()), "model"),
        (form(&[("model", "listen"), ("model", "listen")]), "model"),
        (
            form(&[("model", "listen"), ("response_format", "srt")]),
            "response_format",
        ),
        (
            form(&[("model", "listen"), ("response_format", "vtt")]),
            "response_format",
        ),
        (
            form(&[("model", "listen"), ("response_format", "zq")]),
            "response_format",
        ),
        (
            form(&[("model", "listen"), ("timestamp_granularities[]", "word")]),
            "timestamp_granularities[]",
        ),
        (
            form(&[
                ("model", "listen"),
                ("response_format", "verbose_json"),
                ("timestamp_granularities[]", "zq"),
            ]),
            "timestamp_granularities[]",
        ),
    ];

    for (form, field) in cases {
        let response = post(&gateway, form).await;
        assert_eq!(
            header(&response, "x-speakmux-attempts").as_deref(),
            Some("")
        );
        let body = error_answer(response, 400, "invalid_request").await;
        assert_eq!(body["error"]["param"], field, "{body}");
    }
    assert!(sent(&provider).await.is_empty());
    gateway.stop().await.unwrap();
}

/// Fields the endpoint does not use, `temperature` among them, are skipped.
#[tokio::test]
async fn unknown_fields_and_temperature_are_skipped() {
    let provider = replaying("stt_sync").await;
    let gateway = start(&provider).await;

    let response = post(
        &gateway,
        form(&[
            ("model", "listen"),
            ("temperature", "0.2"),
            ("zq_field", "zq"),
        ]),
    )
    .await;

    assert_eq!(response.status().as_u16(), 200);
    let body = &sent(&provider).await[0];
    assert!(
        !body.contains("temperature") && !body.contains("zq"),
        "{body}"
    );
    gateway.stop().await.unwrap();
}

#[tokio::test]
async fn a_body_that_is_not_a_multipart_form_is_refused() {
    let provider = replaying("stt_sync").await;
    let gateway = start(&provider).await;
    let send = |content_type: &'static str, body: &'static str| {
        client()
            .post(gateway.url(TRANSCRIPTIONS))
            .header("authorization", format!("Bearer {KEY}"))
            .header("content-type", content_type)
            .body(body)
            .send()
    };

    for (content_type, body) in [
        ("application/json", "{\"model\":\"listen\"}"),
        ("multipart/form-data", "--x\r\n"),
        ("multipart/form-data; boundary=zq", "not a form"),
    ] {
        let response = send(content_type, body).await.unwrap();
        error_answer(response, 400, "invalid_request").await;
    }
    assert!(sent(&provider).await.is_empty());
    gateway.stop().await.unwrap();
}

/// A body over `max_request_bytes` gets 413 in the OpenAI shape, whether
/// its length is sent first or only found while it is read.
#[tokio::test]
async fn a_body_over_the_limit_is_refused_with_or_without_its_length() {
    let provider = replaying("stt_sync").await;
    let text = gateway(&provider.uri(), 4_096, "");
    let gateway = Running::start_with(&text, &secrets()).await;

    let with_length = post(&gateway, form(&[("model", "listen")])).await;
    assert_eq!(
        header(&with_length, "x-speakmux-attempts").as_deref(),
        Some("")
    );
    error_answer(with_length, 413, "input_too_large").await;

    let (status, headers, body) = chunked(gateway.addr, 3_000, 2_000).await;
    assert_eq!(status, 413, "{headers}{body}");
    let attempts = headers
        .lines()
        .find(|line| line.starts_with("x-speakmux-attempts:"));
    assert_eq!(
        attempts.map(str::trim_end),
        Some("x-speakmux-attempts:"),
        "{headers}"
    );
    let body: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(body["error"]["code"], "input_too_large");
    assert_eq!(body["error"]["type"], "invalid_request_error");

    assert!(sent(&provider).await.is_empty());
    gateway.stop().await.unwrap();
}
