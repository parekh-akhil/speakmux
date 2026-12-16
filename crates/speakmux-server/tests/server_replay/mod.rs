//! Providers replayed from Groq's recordings through `openai_compatible`
//! entries, a gateway configured over them, and the requests a client of
//! the transcription endpoint sends. Shared by the transcription tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Each test file uses its own part of these helpers.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::Path;

use reqwest::multipart::{Form, Part};
use speakmux_core::testkit::{self, Recording};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use wiremock::matchers::{method, path};
use wiremock::{Match, Mock, MockServer, ResponseTemplate};

use crate::server_common::{KEY, KEY_VARIABLE, Running, env};

/// The path of the endpoint, at the gateway and at a provider.
pub const TRANSCRIPTIONS: &str = "/v1/audio/transcriptions";

/// The speech-to-text model of the entries, and the variable and value of
/// their key.
pub const STT_MODEL: &str = "whisper-large-v3";
pub const PROVIDER_VARIABLE: &str = "ZQ_LOCAL_KEY";
pub const PROVIDER_KEY: &str = "zq-provider-key-0123";

/// One of Groq's committed recordings.
pub fn recording(name: &str) -> Recording {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../speakmux-providers/src/groq/recordings");
    testkit::load(&dir, name).unwrap()
}

/// The answer a server gives for `recording`: its status, headers and body.
pub fn answer(recording: &Recording) -> ResponseTemplate {
    let template = ResponseTemplate::new(recording.status);
    let with_headers = recording
        .headers
        .iter()
        .fold(template, |template, (name, value)| {
            template.insert_header(name.as_str(), value.as_str())
        });
    with_headers.set_body_bytes(recording.body.to_vec())
}

/// A server that gives `recording` to every transcription request.
pub async fn replaying(recording: &str) -> MockServer {
    replaying_when(recording, method("POST")).await
}

/// A server that gives `recording` to a transcription request that
/// `matcher` takes, and status 404 to anything else.
pub async fn replaying_when(recording: &str, matcher: impl Match + 'static) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(TRANSCRIPTIONS))
        .and(matcher)
        .respond_with(answer(&self::recording(recording)))
        .mount(&server)
        .await;
    server
}

/// The bodies of the transcription requests `server` received.
pub async fn sent(server: &MockServer) -> Vec<String> {
    let received = server.received_requests().await.unwrap();
    received
        .iter()
        .filter(|request| request.url.path() == TRANSCRIPTIONS)
        .map(|request| String::from_utf8_lossy(&request.body).into_owned())
        .collect()
}

/// Whether a multipart body holds the text field `name` with `value`.
pub fn has_field(body: &str, name: &str, value: &str) -> bool {
    body.contains(&format!("name=\"{name}\"\r\n\r\n{value}\r\n"))
}

/// A gateway with a body limit of `limit` bytes over one `openai_compatible`
/// entry, `local`, at `uri`, serving `whisper-large-v3` for speech to text
/// and `voice-model` for text to speech; a chain of each kind over them,
/// `listen` and `speak`; no retries. Then `extra`.
pub fn gateway(uri: &str, limit: u64, extra: &str) -> String {
    format!(
        "[server]\nlisten = \"127.0.0.1:0\"\nmax_request_bytes = {limit}\n\n\
         [server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n[retry]\nenabled = false\n\n\
         [providers.local]\nkind = \"openai_compatible\"\nbase_url = \"{uri}/v1\"\n\
         credentials = [\"env:{PROVIDER_VARIABLE}\"]\nstt_models = [\"{STT_MODEL}\"]\n\
         tts_models = [\"voice-model\"]\n\n\
         [chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
         [[chains.listen.steps]]\ntargets = [\"local/{STT_MODEL}\"]\n\n\
         [chains.speak]\nkind = \"tts\"\ndeadline_ms = 20000\n\n\
         [[chains.speak.steps]]\ntargets = [\"local/voice-model\"]\n\n{extra}"
    )
}

/// The environment of a gateway of [`gateway`]: the gateway key and the
/// provider key.
pub fn secrets() -> BTreeMap<String, String> {
    env(&[(PROVIDER_VARIABLE, PROVIDER_KEY)])
}

/// The gateway of [`gateway`] over `provider`, with a limit of 1 MiB.
pub async fn start(provider: &MockServer) -> Running {
    Running::start_with(&gateway(&provider.uri(), 1_048_576, ""), &secrets()).await
}

/// The clip `en-weather.wav` from `testdata/audio/` at the repository root.
pub fn clip() -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/audio/en-weather.wav");
    std::fs::read(path).unwrap()
}

/// A `file` part with `bytes`, the file name `name` and the content type
/// `mime`, each when given.
pub fn file(bytes: Vec<u8>, name: Option<&str>, mime: Option<&str>) -> Part {
    let part = Part::bytes(bytes);
    let part = match name {
        Some(name) => part.file_name(name.to_owned()),
        None => part,
    };
    match mime {
        Some(mime) => part.mime_str(mime).unwrap(),
        None => part,
    }
}

/// A form with the clip as `clip.wav` and the text fields `fields`.
pub fn form(fields: &[(&str, &str)]) -> Form {
    with_fields(
        Form::new().part("file", file(clip(), Some("clip.wav"), Some("audio/wav"))),
        fields,
    )
}

/// `form` with the text fields `fields` added.
pub fn with_fields(form: Form, fields: &[(&str, &str)]) -> Form {
    fields.iter().fold(form, |form, (name, value)| {
        form.text((*name).to_owned(), (*value).to_owned())
    })
}

/// Sends `form` to the transcription endpoint of `gateway`, with the key.
pub async fn post(gateway: &Running, form: Form) -> reqwest::Response {
    crate::server_common::client()
        .post(gateway.url(TRANSCRIPTIONS))
        .header("authorization", format!("Bearer {KEY}"))
        .multipart(form)
        .send()
        .await
        .unwrap()
}

/// The value of the header `name` of `response`, as text.
pub fn header(response: &reqwest::Response, name: &str) -> Option<String> {
    let value = response.headers().get(name)?;
    Some(value.to_str().unwrap().to_owned())
}

/// Sends a multipart body to the transcription endpoint at `addr` without
/// `Content-Length`, in chunks: `first` bytes of a file part and then
/// `more`, and no end. Returns the status line's code, the header lines in
/// lower case and the body of the answer.
pub async fn chunked(addr: SocketAddr, first: usize, more: usize) -> (u16, String, String) {
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let head = format!(
        "POST {TRANSCRIPTIONS} HTTP/1.1\r\nhost: {addr}\r\nauthorization: Bearer {KEY}\r\n\
         content-type: multipart/form-data; boundary=zqboundary\r\n\
         transfer-encoding: chunked\r\nconnection: close\r\n\r\n"
    );
    let part = "--zqboundary\r\ncontent-disposition: form-data; name=\"file\"; \
                filename=\"clip.wav\"\r\ncontent-type: audio/wav\r\n\r\n";
    let mut first_chunk = part.as_bytes().to_vec();
    first_chunk.extend(vec![b'x'; first]);
    stream.write_all(head.as_bytes()).await.unwrap();
    for chunk in [first_chunk, vec![b'y'; more]] {
        let size = format!("{:x}\r\n", chunk.len());
        stream.write_all(size.as_bytes()).await.unwrap();
        stream.write_all(&chunk).await.unwrap();
        stream.write_all(b"\r\n").await.unwrap();
    }
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).await.unwrap();
    let answer = String::from_utf8(answer).unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, head.to_ascii_lowercase(), body.to_owned())
}
