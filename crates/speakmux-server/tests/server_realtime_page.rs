//! Live transcription for the page of the gateway: who may open a session
//! there, what it is told of the cost, and what the page offers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_live;

use serde_json::{Value, json};
use server_live::{Client, Gateway, MODEL};
use speakmux_core::testkit::Cue;

const PAGE: &str = "/admin/api/playground/realtime?intent=transcription";

#[tokio::test]
async fn the_page_opens_a_session_with_its_cookie_and_is_told_the_cost() {
    let scripts = [vec![Cue::Heard(2), Cue::phrase("one")], vec![]];
    let (gateway, _) = Gateway::of(scripts, "").await;
    let own = format!("http://{}", gateway.server.addr);
    let headers = [("cookie", gateway.cookie.as_str()), ("origin", &own)];

    let mut client = Client::open_at(&gateway.server, PAGE, &headers)
        .await
        .unwrap();
    let named = json!({ "transcription": { "model": "listen", "language": "en" } });
    client.update(named).await;
    let updated = client.next().await;
    let cost = &updated["speakmux"]["cost"];
    assert_eq!(cost["usd_per_hour"], 0.288, "{updated}");
    assert!(cost["price_as_of"].as_str().unwrap().starts_with("202"));
    client.audio(b"aa").await;
    while client.next().await["transcript"] != "one" {}
    client.close().await;

    let (row, _) = gateway.row().await;
    assert_eq!(row["source"], "playground");
    assert_eq!(row["live"], true);
    assert_eq!(row["app"], Value::Null);

    // An app is not told what the owner pays.
    let mut app = gateway.client().await;
    app.update(json!({})).await;
    assert_eq!(app.next().await["speakmux"]["cost"], Value::Null);
}

#[tokio::test]
async fn nobody_else_opens_one_there() {
    let (gateway, script) = Gateway::of([], "").await;
    let cookie = ("cookie", gateway.cookie.as_str());

    let key = format!("Bearer {}", server_common::KEY);
    for headers in [&[][..], &[("authorization", key.as_str())]] {
        let refused = Client::open_at(&gateway.server, PAGE, headers).await;
        let (status, body) = refused.err().unwrap();
        assert_eq!(status, 401);
        assert_eq!(body["error"]["code"], "not_signed_in");
    }
    // The admin API refuses a page of another site before the session is asked
    // for; a page of another program on this computer gets that far.
    for (origin, code) in [
        ("http://other.example", "admin_not_local"),
        ("http://localhost:1", "forbidden_origin"),
    ] {
        let other = [cookie, ("origin", origin)];
        let refused = Client::open_at(&gateway.server, PAGE, &other).await;
        let (status, body) = refused.err().unwrap();
        assert_eq!(status, 403, "{origin}");
        assert_eq!(body["error"]["code"], code, "{origin}");
    }
    assert!(script.requests().is_empty());
}

#[tokio::test]
async fn the_page_knows_what_hears_live_speech() {
    let (gateway, _) = Gateway::of([], "").await;

    let services = gateway.read("/services").await;
    let models = services[0]["models"].as_array().unwrap();
    let live = |id: &str| {
        let model = models.iter().find(|model| model["id"] == id).unwrap();
        model["live"].clone()
    };
    assert_eq!(live(MODEL), true);
    assert_eq!(live("aura-2"), false);
    assert_eq!(gateway.read("/routes").await[0]["live"], true);
}
