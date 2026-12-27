//! The admin API's setup, sign-in, sign-out and sessions, and the checks
//! every request to it passes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;

use serde_json::{Value, json};
use server_common::{KEY, WithAdmin, browser, client, config, env, error_answer};

const PASSWORD: &str = "correct horse battery staple";

/// A started server with the admin API and no password yet.
async fn fresh() -> WithAdmin {
    WithAdmin::start(&config(""), &env(&[])).await
}

/// Sets the password with the setup code; the browser is then signed in.
async fn set_up(admin: &WithAdmin, browser: &reqwest::Client) -> reqwest::Response {
    let code = admin.code.clone().unwrap();
    browser
        .post(admin.url("/setup"))
        .json(&json!({ "code": code, "password": PASSWORD }))
        .send()
        .await
        .unwrap()
}

async fn session(admin: &WithAdmin, browser: &reqwest::Client) -> Value {
    let response = browser.get(admin.url("/session")).send().await.unwrap();
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}

fn cookie_of(response: &reqwest::Response) -> String {
    response
        .headers()
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn setup_with_the_code_sets_the_password_and_signs_in_once() {
    let admin = fresh().await;
    let browser = browser();
    assert_eq!(
        session(&admin, &browser).await,
        json!({ "set_up": false, "signed_in": false })
    );

    let response = set_up(&admin, &browser).await;

    assert_eq!(response.status(), 204);
    let cookie = cookie_of(&response);
    assert!(cookie.starts_with("speakmux_session="), "{cookie}");
    assert!(cookie.contains("HttpOnly"), "{cookie}");
    assert!(cookie.contains("SameSite=Strict"), "{cookie}");
    assert!(cookie.contains("Path=/"), "{cookie}");
    assert!(!cookie.contains("Secure"), "{cookie}");
    assert_eq!(
        session(&admin, &browser).await,
        json!({ "set_up": true, "signed_in": true })
    );
    error_answer(set_up(&admin, &browser).await, 409, "already_set_up").await;
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn a_wrong_setup_code_is_refused_and_a_weak_password_too() {
    let admin = fresh().await;
    let browser = browser();
    let wrong = browser
        .post(admin.url("/setup"))
        .json(&json!({ "code": "0".repeat(32), "password": PASSWORD }))
        .send()
        .await
        .unwrap();
    let body = error_answer(wrong, 403, "setup_code_invalid").await;
    assert_eq!(body["error"]["param"], "code");

    let weak = browser
        .post(admin.url("/setup"))
        .json(&json!({ "code": admin.code.clone().unwrap(), "password": "password1234" }))
        .send()
        .await
        .unwrap();
    let body = error_answer(weak, 400, "weak_password").await;
    assert_eq!(body["error"]["param"], "password");

    assert_eq!(
        set_up(&admin, &browser).await.status(),
        204,
        "the code still works"
    );
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn the_password_signs_in_and_a_wrong_one_does_not() {
    let admin = fresh().await;
    set_up(&admin, &browser()).await;
    let browser = browser();
    let sign_in = |password: &'static str| {
        browser
            .post(admin.url("/sign-in"))
            .json(&json!({ "password": password }))
            .send()
    };

    error_answer(
        sign_in("not the password").await.unwrap(),
        401,
        "wrong_password",
    )
    .await;
    error_answer(
        browser.get(admin.url("/status")).send().await.unwrap(),
        401,
        "not_signed_in",
    )
    .await;
    assert_eq!(sign_in(PASSWORD).await.unwrap().status(), 204);
    assert_eq!(
        browser
            .get(admin.url("/status"))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn signing_out_ends_the_session_and_removes_the_cookie() {
    let admin = fresh().await;
    let browser = browser();
    let response = set_up(&admin, &browser).await;
    let cookie = cookie_of(&response);
    let id = cookie.split(';').next().unwrap().to_owned();

    let out = browser.post(admin.url("/sign-out")).send().await.unwrap();

    assert_eq!(out.status(), 204);
    assert!(cookie_of(&out).contains("Max-Age=0"));
    assert_eq!(
        session(&admin, &browser).await,
        json!({ "set_up": true, "signed_in": false })
    );
    // The old identifier no longer opens anything, even sent by hand.
    let old = client()
        .get(admin.url("/status"))
        .header("cookie", id)
        .send()
        .await
        .unwrap();
    error_answer(old, 401, "not_signed_in").await;
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn a_change_without_the_header_or_from_another_site_is_refused_and_changes_nothing() {
    let admin = fresh().await;
    let code = admin.code.clone().unwrap();
    let body = json!({ "code": code, "password": PASSWORD });
    let plain = client();
    let tries = [
        plain.post(admin.url("/setup")).json(&body),
        plain
            .post(admin.url("/setup"))
            .header("x-speakmux-request", "1")
            .header("sec-fetch-site", "cross-site")
            .json(&body),
        plain
            .post(admin.url("/setup"))
            .header("x-speakmux-request", "1")
            .header("origin", "http://evil.example")
            .json(&body),
        plain
            .post(admin.url("/setup"))
            .header("sec-fetch-site", "same-origin")
            .json(&body),
    ];
    for request in tries {
        error_answer(request.send().await.unwrap(), 403, "forbidden_origin").await;
    }
    let state = session(&admin, &browser()).await;
    assert_eq!(state["set_up"], false, "nothing was set");
    // From a browser without Sec-Fetch-Site, the Origin of the gateway does.
    let origin = admin.server.url("");
    let own = plain
        .post(admin.url("/setup"))
        .header("x-speakmux-request", "1")
        .header("origin", origin)
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(own.status(), 204);
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn after_five_wrong_passwords_the_next_try_waits() {
    let admin = fresh().await;
    set_up(&admin, &browser()).await;
    let browser = browser();
    let wrong = || {
        browser
            .post(admin.url("/sign-in"))
            .json(&json!({ "password": "not the password at all" }))
            .send()
    };
    for _ in 0..5 {
        error_answer(wrong().await.unwrap(), 401, "wrong_password").await;
    }

    let waiting = wrong().await.unwrap();

    assert_eq!(waiting.headers().get("retry-after").unwrap(), "1");
    error_answer(waiting, 429, "too_many_tries").await;
    admin.server.stop().await.unwrap();
}

/// The most wrong tries of one address that may be looked at since `started`:
/// five are free, and the next ones come after 1, 2, 4 and so on seconds.
fn allowed(started: std::time::Instant) -> usize {
    5 + usize::try_from((started.elapsed().as_secs() + 1).ilog2()).unwrap()
}

/// Sends `count` sign-ins with `password` at the same moment.
async fn sign_in_together(
    admin: &WithAdmin,
    password: &str,
    count: usize,
) -> Vec<reqwest::Response> {
    let mut tries = tokio::task::JoinSet::new();
    for _ in 0..count {
        let request = browser()
            .post(admin.url("/sign-in"))
            .json(&json!({ "password": password }));
        tries.spawn(async move { request.send().await.unwrap() });
    }
    tries.join_all().await
}

#[tokio::test]
async fn wrong_passwords_sent_together_get_no_more_tries_than_one_by_one() {
    let admin = fresh().await;
    set_up(&admin, &browser()).await;

    let started = std::time::Instant::now();
    let mut wrong = 0;
    for response in sign_in_together(&admin, "not the password at all", 60).await {
        if response.status() == 401 {
            wrong += 1;
            error_answer(response, 401, "wrong_password").await;
        } else {
            assert!(response.headers().contains_key("retry-after"));
            error_answer(response, 429, "too_many_tries").await;
        }
    }

    assert!((5..=allowed(started)).contains(&wrong), "{wrong} checked");
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn the_right_password_works_once_the_wait_after_a_burst_is_over() {
    let admin = fresh().await;
    set_up(&admin, &browser()).await;
    sign_in_together(&admin, "not the password at all", 20).await;

    let right = loop {
        let mut answers = sign_in_together(&admin, PASSWORD, 1).await;
        let answer = answers.pop().unwrap();
        let Some(wait) = answer.headers().get("retry-after") else {
            break answer;
        };
        let seconds: u64 = wait.to_str().unwrap().parse().unwrap();
        tokio::time::sleep(std::time::Duration::from_secs(seconds)).await;
    };

    assert_eq!(right.status(), 204);
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn right_passwords_leave_no_failures_behind() {
    let admin = fresh().await;
    set_up(&admin, &browser()).await;
    for _ in 0..6 {
        for answer in sign_in_together(&admin, PASSWORD, 1).await {
            assert_eq!(answer.status(), 204);
        }
    }
    for _ in 0..5 {
        for answer in sign_in_together(&admin, "not the password at all", 1).await {
            error_answer(answer, 401, "wrong_password").await;
        }
    }
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn a_request_that_tests_no_password_counts_no_failure() {
    let admin = fresh().await;
    let post = |path: &str, body: &Value| browser().post(admin.url(path)).json(body).send();
    let code = admin.code.clone().unwrap();
    for _ in 0..6 {
        let not_set_up = post("/sign-in", &json!({ "password": PASSWORD })).await;
        error_answer(not_set_up.unwrap(), 409, "not_set_up").await;
        let no_password = post("/sign-in", &json!({ "word": PASSWORD })).await;
        error_answer(no_password.unwrap(), 400, "invalid_request").await;
        let weak = post("/setup", &json!({ "code": code, "password": "short" })).await;
        error_answer(weak.unwrap(), 400, "weak_password").await;
    }
    assert_eq!(set_up(&admin, &browser()).await.status(), 204);
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn wrong_setup_codes_sent_together_wait_too() {
    let admin = fresh().await;
    let started = std::time::Instant::now();
    let mut tries = tokio::task::JoinSet::new();
    for _ in 0..30 {
        let request = browser()
            .post(admin.url("/setup"))
            .json(&json!({ "code": "0".repeat(32), "password": PASSWORD }));
        tries.spawn(async move { request.send().await.unwrap().status().as_u16() });
    }
    let answers = tries.join_all().await;

    let wrong = answers.iter().filter(|status| **status == 403).count();
    let waiting = answers.iter().filter(|status| **status == 429).count();
    assert!((5..=allowed(started)).contains(&wrong), "{wrong} checked");
    assert_eq!(wrong + waiting, 30);
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn sign_in_before_setup_says_to_set_up_first() {
    let admin = fresh().await;
    let response = browser()
        .post(admin.url("/sign-in"))
        .json(&json!({ "password": PASSWORD }))
        .send()
        .await
        .unwrap();

    error_answer(response, 409, "not_set_up").await;
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn a_body_that_is_not_the_endpoints_is_refused() {
    let admin = fresh().await;
    let response = browser()
        .post(admin.url("/sign-in"))
        .body("password=x")
        .send()
        .await
        .unwrap();

    error_answer(response, 400, "invalid_request").await;
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn the_admin_api_needs_no_gateway_key_and_the_public_api_still_does() {
    let admin = fresh().await;
    let browser = browser();
    set_up(&admin, &browser).await;

    assert_eq!(
        browser
            .get(admin.url("/status"))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    let public = browser
        .get(admin.server.url("/v1/models"))
        .send()
        .await
        .unwrap();
    error_answer(public, 401, "invalid_api_key").await;
    let keyed = client()
        .get(admin.server.url("/v1/models"))
        .header("authorization", format!("Bearer {KEY}"))
        .send()
        .await
        .unwrap();
    assert_eq!(keyed.status(), 200);
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn an_unknown_admin_path_is_not_the_page() {
    let admin = fresh().await;
    let response = browser()
        .get(admin.url("/nothing-here"))
        .header("accept", "text/html")
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), 404);
    let body: Value = response.json().await.unwrap();
    assert!(body["error"]["code"].is_string(), "{body}");
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn the_store_keeps_no_password_and_no_session_identifier() {
    let admin = fresh().await;
    let browser = browser();
    let response = set_up(&admin, &browser).await;
    let cookie = cookie_of(&response);
    let id = cookie
        .split(';')
        .next()
        .unwrap()
        .trim_start_matches("speakmux_session=")
        .to_owned();
    admin.server.stop().await.unwrap();

    let mut stored = Vec::new();
    for entry in std::fs::read_dir(admin.folder.path()).unwrap() {
        stored.extend(std::fs::read(entry.unwrap().path()).unwrap());
    }
    let stored = String::from_utf8_lossy(&stored);
    assert!(!stored.contains(PASSWORD));
    assert!(!stored.contains(&id));
    assert!(stored.contains("$argon2id$"));
}
