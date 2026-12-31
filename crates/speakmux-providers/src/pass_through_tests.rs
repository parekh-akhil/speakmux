//! What an app may call through the gateway, and what of its request and of
//! the answer is passed on.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::*;
use crate::{deepgram, gemini, gnani, groq, openai, openai_compatible, sarvam};
use speakmux_core::speech::pass_through_client;
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "zq-provider-key";

fn at(native: Native, base_url: Option<&str>, reach: Passthrough) -> PassThrough {
    let client = pass_through_client(reqwest::Client::builder().no_proxy()).unwrap();
    let base_url = base_url.map(|url| Url::parse(url).unwrap());
    let keys = vec![(client, Credential::new(KEY.to_owned()))];
    PassThrough::new(native, base_url.as_ref(), reach, Strategy::Ordered, keys)
        .unwrap()
        .unwrap()
}

fn address(through: &PassThrough, method: Method, path: &str) -> Result<String, Refusal> {
    let found = through.find(&method, path, None)?;
    Ok(found.url.to_string())
}

#[test]
fn each_kind_reaches_its_speech_endpoints_at_its_own_address() {
    let reached = [
        (deepgram::NATIVE, "https://api.deepgram.com", "/v1/listen"),
        (
            gemini::NATIVE,
            "https://generativelanguage.googleapis.com",
            "/v1beta/models/gemini-3.8-flash-tts:generateContent",
        ),
        (
            gnani::NATIVE,
            "https://api.vachana.ai",
            "/api/v1/tts/inference",
        ),
        (
            groq::NATIVE,
            "https://api.groq.com",
            "/openai/v1/audio/transcriptions",
        ),
        (
            openai::NATIVE,
            "https://api.openai.com",
            "/v1/audio/transcriptions",
        ),
        (
            sarvam::NATIVE,
            "https://api.sarvam.ai",
            "/text-to-speech/stream",
        ),
    ];
    for (native, host, path) in reached {
        let through = at(native, None, Passthrough::Speech);
        assert_eq!(
            address(&through, Method::POST, path),
            Ok(format!("{host}{path}"))
        );
        assert_eq!(
            address(&through, Method::GET, path),
            Err(Refusal::Endpoint),
            "{path} with another method"
        );
        for endpoint in native.endpoints {
            let path = endpoint.path.replace("{id}", "some-model.v2_1");
            let method = if endpoint.post {
                Method::POST
            } else {
                Method::GET
            };
            let found = through.find(&method, &path, None).unwrap();
            assert_eq!(found.endpoint, endpoint.path);
        }
    }
    let local = at(
        openai_compatible::NATIVE,
        Some("http://127.0.0.1:9000/deep/v1/"),
        Passthrough::Speech,
    );
    assert_eq!(
        address(&local, Method::POST, "/audio/speech"),
        Ok("http://127.0.0.1:9000/deep/v1/audio/speech".to_owned())
    );
    assert_eq!(
        address(&local, Method::GET, "/models/org/whisper-large"),
        Ok("http://127.0.0.1:9000/deep/v1/models/org/whisper-large".to_owned())
    );
}

#[test]
fn the_rest_of_an_account_is_out_of_reach_until_all_is_set() {
    let account = [
        (Method::POST, "/v1/projects/abc/keys"),
        (Method::GET, "/v1/projects"),
        (Method::DELETE, "/v1/models/nova-3"),
        (Method::POST, "/v1/listen/"),
        (Method::POST, "/V1/listen"),
    ];
    let speech = at(deepgram::NATIVE, None, Passthrough::Speech);
    let all = at(deepgram::NATIVE, None, Passthrough::All);
    for (method, path) in account {
        assert_eq!(
            address(&speech, method.clone(), path),
            Err(Refusal::Endpoint),
            "{path}"
        );
        let found = all.find(&method, path, None).unwrap();
        assert_eq!(found.endpoint, OTHER_ENDPOINT);
        assert_eq!(
            found.url.as_str(),
            format!("https://api.deepgram.com{path}")
        );
    }
    let found = all.find(&Method::POST, "/v1/speak", None).unwrap();
    assert_eq!(found.endpoint, "/v1/speak");
}

#[test]
fn a_path_that_could_mean_another_is_refused() {
    let climbing = [
        "",
        "/",
        "v1/listen",
        "//evil.example/v1/listen",
        "/v1//listen",
        "/v1/speak/../projects",
        "/v1/./listen",
        "/..",
        "/v1/%2e%2e/projects",
        "/v1/%2E./projects",
        "/v1/.%2e/projects",
        "/v1/..;/projects",
        "/v1/..;a=b/projects",
        "/v1/%2e%2e;/projects",
        "/v1/models%2f..%2fprojects",
        "/v1/models%2Fnova",
        "/v1/models%5cnova",
        "/v1/models\\..\\projects",
        "/v1/%252e%252e/projects",
        "/v1/%00",
        "/v1/%0d%0aHost:evil",
        "/v1/%zz",
        "/v1/%2",
        "/@evil.example/%",
    ];
    for reach in [Passthrough::Speech, Passthrough::All] {
        let through = at(deepgram::NATIVE, None, reach);
        for path in climbing {
            assert_eq!(
                address(&through, Method::GET, path),
                Err(Refusal::Path),
                "{path:?}"
            );
        }
    }
    // Under `all` these are ordinary paths of the provider, and stay there.
    let all = at(deepgram::NATIVE, None, Passthrough::All);
    for path in [
        "/@evil.example/x",
        "/:80/x",
        "/https:evil.example",
        "/v1/a%20b",
    ] {
        assert_eq!(
            address(&all, Method::GET, path),
            Ok(format!("https://api.deepgram.com{path}")),
        );
    }
    // What a parser would write another way is refused, not mended.
    for path in ["/v1/a?b", "/v1/a#b", "/v1/a\u{e9}", "/v1/a b"] {
        assert_eq!(
            address(&all, Method::GET, path),
            Err(Refusal::Path),
            "{path:?}"
        );
    }
}

#[test]
fn the_part_an_app_chooses_is_a_plain_name() {
    let through = at(gemini::NATIVE, None, Passthrough::Speech);
    for path in [
        "/v1beta/models/a:generateContent",
        "/v1beta/models/gemini-3.5_x:streamGenerateContent",
    ] {
        assert!(address(&through, Method::POST, path).is_ok(), "{path}");
    }
    for path in [
        "/v1beta/models/:generateContent",
        "/v1beta/models/a/b:generateContent",
        "/v1beta/models/a:delete:generateContent",
        "/v1beta/models/a%20b:generateContent",
        "/v1beta/models/a:predict",
        "/v1beta/tunedModels/a:generateContent",
    ] {
        assert_eq!(
            address(&through, Method::POST, path),
            Err(Refusal::Endpoint),
            "{path}"
        );
    }
}

#[test]
fn a_query_that_carries_a_key_is_refused_and_others_go_as_written() {
    let through = at(gemini::NATIVE, None, Passthrough::Speech);
    let find = |query: &str| {
        through
            .find(&Method::GET, "/v1beta/models", Some(query))
            .map(|found| found.url.to_string())
    };
    for query in [
        "key=smx_1",
        "pageSize=2&key=smx_1",
        "KEY=smx_1",
        "%6bey=smx_1",
        "a=b;key=smx_1",
        "+key=1",
        "api_key=1",
        "access_token=1",
        "token=1",
        "$httpHeaders=Authorization:x",
        "%24httpMethod=DELETE",
        "$$httpHeaders=x",
        "%256bey=1",
        "%zz=1",
    ] {
        assert_eq!(find(query), Err(Refusal::Query), "{query}");
    }
    for query in [
        "pageSize=2&pageToken=abc",
        "alt=sse",
        "keyterm=speakmux%20one",
        "",
    ] {
        assert_eq!(
            find(query),
            Ok(format!(
                "https://generativelanguage.googleapis.com/v1beta/models?{query}"
            ))
        );
    }
}

fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (name, value) in pairs {
        map.append(*name, HeaderValue::from_str(value).unwrap());
    }
    map
}

fn names(map: &HeaderMap) -> Vec<&str> {
    let mut names: Vec<&str> = map.keys().map(HeaderName::as_str).collect();
    names.sort_unstable();
    names
}

#[test]
fn no_key_and_nothing_of_the_apps_network_is_sent_on() {
    let sent = request_headers(&headers(&[
        ("authorization", "Bearer smx_app"),
        ("x-goog-api-key", "smx_app"),
        ("x-api-key-id", "smx_app"),
        ("x-api-key", "anything"),
        ("x-note", "my key is smx_app"),
        ("cookie", "speakmux_session=1"),
        ("origin", "http://127.0.0.1:8080"),
        ("referer", "http://127.0.0.1:8080/speak"),
        ("host", "127.0.0.1:8080"),
        ("x-forwarded-for", "10.0.0.7"),
        ("x-real-ip", "10.0.0.7"),
        ("forwarded", "for=10.0.0.7"),
        ("proxy-authorization", "Basic x"),
        ("sec-fetch-site", "same-origin"),
        ("x-speakmux-request", "1"),
        ("x-http-method-override", "DELETE"),
        ("connection", "keep-alive, X-Hop"),
        ("x-hop", "1"),
        ("transfer-encoding", "chunked"),
        ("content-length", "12"),
        ("expect", "100-continue"),
        ("content-type", "audio/wav"),
        ("accept", "application/json"),
        ("user-agent", "deepgram-sdk/7"),
        ("x-client", "a"),
        ("x-client", "b"),
    ]));
    assert_eq!(
        names(&sent),
        ["accept", "content-type", "user-agent", "x-client"]
    );
    assert_eq!(sent.get_all("x-client").iter().count(), 2);
}

#[test]
fn an_answer_sets_nothing_for_the_gateways_address_and_repeats_no_key() {
    let key = Credential::new(KEY.to_owned());
    let given = answer_headers(
        &headers(&[
            ("content-type", "audio/wav"),
            ("content-length", "4"),
            ("dg-request-id", "abc"),
            ("retry-after", "3"),
            ("x-echo", "Token zq-provider-key"),
            ("set-cookie", "a=b"),
            ("access-control-allow-origin", "*"),
            ("content-security-policy", "default-src *"),
            ("clear-site-data", "\"*\""),
            ("connection", "x-hop"),
            ("x-hop", "1"),
            ("transfer-encoding", "chunked"),
            ("x-speakmux-provider", "other"),
            ("link", "</a>; rel=preload"),
            ("refresh", "0; url=http://evil.example"),
        ]),
        Used(&key),
    );
    assert_eq!(
        names(&given),
        [
            "content-length",
            "content-type",
            "dg-request-id",
            "retry-after"
        ]
    );
}

#[test]
fn it_shows_no_key_and_is_nothing_when_off() {
    let through = at(deepgram::NATIVE, None, Passthrough::All);
    assert!(!format!("{through:?}").contains(KEY));
    let off = PassThrough::new(
        deepgram::NATIVE,
        None,
        Passthrough::Off,
        Strategy::Ordered,
        Vec::new(),
    );
    assert!(off.unwrap().is_none());
}

/// A server that answers with `answer`, and an entry of two keys there.
async fn two_keys(answer: ResponseTemplate, strategy: Strategy) -> (MockServer, PassThrough) {
    let server = MockServer::start().await;
    Mock::given(any()).respond_with(answer).mount(&server).await;
    let base_url = Url::parse(&server.uri()).unwrap();
    let keys = ["zq-first", "zq-second"].map(|key| {
        let client = pass_through_client(reqwest::Client::builder().no_proxy()).unwrap();
        (client, Credential::new(key.to_owned()))
    });
    let native = openai_compatible::NATIVE;
    let through = PassThrough::new(
        native,
        Some(&base_url),
        Passthrough::Speech,
        strategy,
        keys.into(),
    );
    (server, through.unwrap().unwrap())
}

async fn call(through: &PassThrough) -> Result<StatusCode, ErrorKind> {
    let found = through.find(&Method::GET, "/models", None).unwrap();
    let sent = through.send(found, &HeaderMap::new(), Bytes::new()).await;
    sent.map(|(answer, _)| answer.status())
        .map_err(|error| error.kind())
}

#[tokio::test]
async fn keys_take_turns_only_when_the_entry_says_so_and_a_call_is_made_once() {
    let used = [
        (Strategy::Ordered, ["zq-first", "zq-first", "zq-first"]),
        (Strategy::RoundRobin, ["zq-first", "zq-second", "zq-first"]),
    ];
    for (strategy, keys) in used {
        let (server, through) = two_keys(ResponseTemplate::new(500), strategy).await;
        for _ in 0..3 {
            let answered = call(&through).await;
            assert_eq!(answered, Ok(StatusCode::INTERNAL_SERVER_ERROR));
        }
        let seen = server.received_requests().await.unwrap();
        let sent: Vec<_> = seen
            .iter()
            .map(|request| request.headers["authorization"].clone())
            .collect();
        assert_eq!(sent, keys.map(|key| format!("Bearer {key}")));
    }
}

#[tokio::test]
async fn a_redirect_and_a_proxys_refusal_are_no_answers() {
    let moved = ResponseTemplate::new(302).append_header("location", "/v1/projects");
    let (server, through) = two_keys(moved, Strategy::Ordered).await;
    assert_eq!(call(&through).await, Err(ErrorKind::InvalidResponse));
    assert_eq!(server.received_requests().await.unwrap().len(), 1);

    let (_server, through) = two_keys(ResponseTemplate::new(407), Strategy::Ordered).await;
    assert_eq!(call(&through).await, Err(ErrorKind::Transport));

    let (_server, through) = two_keys(ResponseTemplate::new(304), Strategy::Ordered).await;
    assert_eq!(call(&through).await, Ok(StatusCode::NOT_MODIFIED));
}
