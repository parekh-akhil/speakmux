//! The check behind each kind's `cap_common_passthrough`: what an app's call
//! at `/passthrough/` looks like to the provider, at a local server.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use bytes::Bytes;
use reqwest::Method;
use reqwest::header::{HeaderMap, HeaderValue};
use speakmux_core::config::{Passthrough, Strategy};
use speakmux_core::speech::{Credential, pass_through_client};
use url::Url;
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::pass_through::{Native, PassThrough};

const KEY: &str = "zq-provider-key";
const APPS_KEY: &str = "smx_zq_app_key";

/// Calls every endpoint of `native` as the provider's own library does, with
/// a gateway key where that library puts the provider's, and checks that the
/// provider gets the call as it was made, its own key in the header `name` as
/// `value`, and the gateway key nowhere.
pub(crate) async fn passes_through(native: Native, name: &'static str, value: &str) {
    let server = MockServer::start().await;
    let answer = ResponseTemplate::new(200).set_body_bytes(b"answered".as_slice());
    Mock::given(any()).respond_with(answer).mount(&server).await;
    let fixed = Url::parse(native.base_url.unwrap()).unwrap();
    let base_url = format!("{}{}", server.uri(), fixed.path().trim_end_matches('/'));
    let client = pass_through_client(reqwest::Client::builder().no_proxy()).unwrap();
    let through = PassThrough::new(
        native,
        Some(&Url::parse(&base_url).unwrap()),
        Passthrough::Speech,
        Strategy::Ordered,
        vec![(client, Credential::new(KEY.to_owned()))],
    )
    .unwrap()
    .unwrap();

    let mut headers = HeaderMap::new();
    let sent = value.replace(KEY, APPS_KEY);
    headers.insert(name, HeaderValue::from_str(&sent).unwrap());
    headers.insert("content-type", HeaderValue::from_static("audio/wav"));
    assert!(!native.endpoints.is_empty());
    for endpoint in native.endpoints {
        let (method, path) = endpoint.parts();
        let path = path.replace("{id}", "some-model");
        let body = match method {
            Method::POST => Bytes::from_static(b"spoken"),
            _ => Bytes::new(),
        };
        let found = through.find(&method, &path, Some("a=b%20c")).unwrap();
        let (answer, _) = through.send(found, &headers, body.clone()).await.unwrap();
        assert_eq!(answer.bytes().await.unwrap().as_ref(), b"answered");

        let seen = server.received_requests().await.unwrap().pop().unwrap();
        assert_eq!(
            (seen.method.as_str(), seen.url.path()),
            (method.as_str(), path.as_str())
        );
        assert_eq!(seen.url.query(), Some("a=b%20c"));
        assert_eq!(seen.body, body);
        assert_eq!(seen.headers["content-type"], "audio/wav");
        let keys: Vec<_> = seen.headers.get_all(name).iter().collect();
        assert_eq!(keys, [value]);
        assert!(!format!("{:?}", seen.headers).contains(APPS_KEY));
    }
}
