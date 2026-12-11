//! The credential: how it goes on the wire, and what happens when it cannot.

use serde_json::json;
use speakmux_core::speech::{
    Credential, ErrorKind, ProviderContext, SttProvider, TtsProvider, http_client,
};
use speakmux_core::testkit::silent;
use url::Url;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

use super::super::{OpenAiCompatible, VendorOptions};
use super::{WAV, stt_request, tts_request};

/// A context with `credential` as it might come out of a configuration file.
fn context_with(credential: &str) -> ProviderContext {
    ProviderContext {
        http: http_client().unwrap(),
        credential: Credential::new(credential.to_owned()),
    }
}

/// Matches a request with exactly one `authorization` header, whose value is
/// exactly `expected`.
fn authorization_is(expected: &'static str) -> impl Fn(&Request) -> bool {
    move |request: &Request| {
        let sent: Vec<&[u8]> = request
            .headers
            .get_all("authorization")
            .iter()
            .map(|value| value.as_bytes())
            .collect();
        sent == [expected.as_bytes()]
    }
}

/// The adapter with `credential`, pointed at the `/v1/` path of `server`.
fn provider_at(server: &MockServer, credential: &str) -> OpenAiCompatible {
    let base_url = Url::parse(&format!("{}/v1/", server.uri())).unwrap();
    OpenAiCompatible::new(base_url, context_with(credential), VendorOptions::default())
}

#[tokio::test]
async fn the_authorization_header_is_exactly_bearer_and_the_credential() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/audio/transcriptions"))
        .and(authorization_is("Bearer key-abc.123_XYZ"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "text": "hello" })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/audio/speech"))
        .and(authorization_is("Bearer key-abc.123_XYZ"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(WAV))
        .mount(&server)
        .await;
    let provider = provider_at(&server, "key-abc.123_XYZ");

    let transcript = provider.transcribe(stt_request()).await.unwrap();
    let speech = provider.synthesize(tts_request()).await.unwrap();

    assert_eq!(transcript.text, "hello");
    assert_eq!(speech.audio.as_ref(), WAV);
}

#[tokio::test]
async fn a_request_with_another_authorization_value_is_not_matched() {
    let server = MockServer::start().await;
    Mock::given(authorization_is("Bearer another-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "text": "hello" })))
        .mount(&server)
        .await;

    let error = provider_at(&server, "key-abc.123_XYZ")
        .transcribe(stt_request())
        .await
        .unwrap_err();

    assert_eq!(error.status(), Some(404));
}

#[tokio::test]
async fn a_padded_credential_is_sent_trimmed_and_redacted_when_the_server_echoes_it() {
    let said = "Incorrect API key provided: padded-key-123.";
    let server = MockServer::start().await;
    Mock::given(authorization_is("Bearer padded-key-123"))
        .respond_with(
            ResponseTemplate::new(401).set_body_json(json!({ "error": { "message": said } })),
        )
        .mount(&server)
        .await;

    let error = provider_at(&server, "  padded-key-123\n")
        .transcribe(stt_request())
        .await
        .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::Auth);
    assert_eq!(error.status(), Some(401));
    assert_eq!(error.to_string(), "Incorrect API key provided: [redacted].");
    assert!(!format!("{error:?}").contains("padded-key-123"));
}

#[tokio::test]
async fn a_credential_that_is_not_a_header_value_is_an_auth_error_and_sends_nothing() {
    let unusable = [
        "zqx1\nzqx2",
        "zqx1\rzqx2",
        "zqx1\u{0}zqx2",
        "zqx1\u{7f}zqx2",
        "zqx1\u{85}zqx2",
        "zqx1\u{e9}zqx2",
    ];
    let server = silent().await;
    for credential in unusable {
        let provider = OpenAiCompatible::new(
            server.url(),
            context_with(credential),
            VendorOptions::default(),
        );

        let heard = provider.transcribe(stt_request()).await.unwrap_err();
        let spoken = provider.synthesize(tts_request()).await.unwrap_err();

        for error in [heard, spoken] {
            assert_eq!(error.kind(), ErrorKind::Auth, "{credential:?}");
            assert_eq!(error.code(), "provider_auth");
            assert!(!error.is_retryable());
            assert_eq!(error.status(), None);
            assert_eq!(
                error.to_string(),
                "the credential cannot be sent: it holds a character that is not allowed in a header"
            );
            assert!(!format!("{error:?}").contains("zqx"), "{error:?}");
        }
        assert!(server.last_request().is_none(), "{credential:?}");
    }
}

#[tokio::test]
async fn an_empty_credential_is_an_auth_error_and_sends_nothing() {
    let server = silent().await;
    for credential in ["", " ", "\t \r\n"] {
        let provider = OpenAiCompatible::new(
            server.url(),
            context_with(credential),
            VendorOptions::default(),
        );

        let heard = provider.transcribe(stt_request()).await.unwrap_err();
        let spoken = provider.synthesize(tts_request()).await.unwrap_err();

        for error in [heard, spoken] {
            assert_eq!(error.kind(), ErrorKind::Auth, "{credential:?}");
            assert_eq!(error.code(), "provider_auth");
            assert!(!error.is_retryable());
            assert_eq!(error.status(), None);
            assert_eq!(
                error.to_string(),
                "no credential is set for this provider, so nothing was sent"
            );
        }
        assert!(server.last_request().is_none(), "{credential:?}");
    }
}
