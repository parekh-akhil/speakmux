//! `GET /admin/api/telemetry` and the change that turns the usage counts on
//! and off.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;

use serde_json::{Value, json};
use server_common::{WithAdmin, browser, config, env};

const PASSWORD: &str = "correct horse battery staple";

#[tokio::test]
async fn the_admin_reads_what_would_be_sent_and_turns_it_on_and_off() {
    let gateway = WithAdmin::start(&config(""), &env(&[])).await;
    let browser = browser();
    let refused = browser.get(gateway.url("/telemetry")).send().await.unwrap();
    assert_eq!(refused.status(), 401);
    let code = gateway.code.clone().unwrap();
    let signed_in = browser
        .post(gateway.url("/setup"))
        .json(&json!({ "code": code, "password": PASSWORD }))
        .send()
        .await
        .unwrap();
    assert_eq!(signed_in.status(), 204);
    let read = async |path: &str| -> Value {
        let answer = browser.get(gateway.url(path)).send().await.unwrap();
        assert_eq!(answer.status(), 200);
        answer.json().await.unwrap()
    };

    let before = read("/telemetry").await;
    assert_eq!(before["enabled"], false);
    assert_eq!(before["decided"], false);
    assert_eq!(before["held"], "no_address");
    assert_eq!(before["report"]["once"], "0000000000000000");
    assert_eq!(before["sent"], Value::Null);

    for on in [true, false] {
        let version = read("/config").await["running_version"].clone();
        let saved = browser
            .post(gateway.url("/config/changes"))
            .json(&json!({
                "version": version,
                "changes": [{ "op": "telemetry", "on": on }],
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(saved.status(), 200);
        let after = read("/telemetry").await;
        assert_eq!(after["enabled"], on);
        assert_eq!(after["decided"], true);
        let text = std::fs::read_to_string(&gateway.config).unwrap();
        assert!(text.contains(&format!("[telemetry]\nenabled = {on}\n")));
    }
}
