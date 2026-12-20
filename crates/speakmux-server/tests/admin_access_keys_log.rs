//! The log of access keys: a key is named by its number, never written.
//! Alone in its file, because its subscriber must see every line.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod access_common;
mod server_common;
mod server_replay;

use std::sync::Arc;

use access_common::Gateway;
use serde_json::json;
use server_common::KEY_VARIABLE;

/// What a subscriber wrote, shared with the test.
#[derive(Clone, Default)]
struct Captured(Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn the_log_names_a_key_by_its_number_and_never_holds_it() {
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let gateway = Gateway::start(&format!("keys = [\"env:{KEY_VARIABLE}\"]")).await;

    let (id, secret) = gateway.make("Kitchen radio").await;
    assert_eq!(gateway.transcribe(Some(&secret)).await, 200);
    gateway.edit(id, &json!({ "on": false })).await;
    assert_eq!(gateway.transcribe(Some(&secret)).await, 401);
    gateway
        .send(
            reqwest::Method::DELETE,
            &format!("/access-keys/{id}"),
            &json!({}),
        )
        .await;

    let text = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
    assert!(!text.contains(&secret), "{text}");
    assert!(!text.contains(&secret[4..]), "{text}");
    for line in [
        "an access key was made",
        "an access key was changed",
        "an access key was deleted",
    ] {
        assert!(text.contains(line), "{line}: {text}");
    }
}
