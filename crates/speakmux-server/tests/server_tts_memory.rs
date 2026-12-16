//! The memory one speech request takes. This test binary has its own
//! allocator, which counts the bytes held at each moment; it measures the
//! most that a request of 5 MiB holds above what the test held before it,
//! from the body buffer of the gateway to the answer or the call to the
//! provider. The request is made in process, as one piece, so the count
//! does not depend on timing; and the test is the only one in this binary,
//! so that nothing else allocates while it counts.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;
mod server_speech;

use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes, to_bytes};
use axum::http::{Request, header};
use hyper::service::Service;
use hyper_util::service::TowerToHyperService;
use peak_alloc::PeakAlloc;
use server_common::{KEY, state};
use server_replay::{gateway, secrets};
use server_speech::{SPEECH, speaking};
use speakmux_server::app;

#[global_allocator]
static ALLOCATOR: PeakAlloc = PeakAlloc;

/// The size of each body, and the most a request may hold above what was
/// held before it, as a multiple of that size.
const BODY: usize = 5 * 1024 * 1024;
const LIMIT_IN_BODIES: usize = 4;

/// What the body of a test holds in the place `P` stands for.
struct Shape {
    name: &'static str,
    payload: fn() -> String,
}

/// A list of small objects: the shape that took about 100 times its size.
fn objects() -> String {
    let mut list = String::with_capacity(BODY);
    list.push('[');
    while list.len() < BODY - 16 {
        list.push_str(r#"{"a":1},"#);
    }
    list.push_str(r#"{"a":1}]"#);
    list
}

/// A list of numbers: 30 to 50 times its size, as a value.
fn numbers() -> String {
    let mut list = String::with_capacity(BODY);
    list.push('[');
    while list.len() < BODY - 16 {
        list.push_str("1,");
    }
    list.push_str("1]");
    list
}

/// Lists inside lists, as deep as the body allows.
fn nested() -> String {
    format!("{}{}", "[".repeat(BODY / 2 - 2), "]".repeat(BODY / 2 - 2))
}

/// Objects inside objects, as deep as the body allows.
fn nested_objects() -> String {
    let depth = BODY / 7 - 2;
    format!("{}1{}", r#"{"a":"#.repeat(depth), "}".repeat(depth))
}

const SHAPES: [Shape; 4] = [
    Shape {
        name: "list of small objects",
        payload: objects,
    },
    Shape {
        name: "list of numbers",
        payload: numbers,
    },
    Shape {
        name: "lists in lists",
        payload: nested,
    },
    Shape {
        name: "objects in objects",
        payload: nested_objects,
    },
];

/// Where the shape is written in a body, what it is, and the status of
/// the answer.
struct Place {
    name: &'static str,
    body: fn(&str) -> String,
    status: u16,
}

const PLACES: [Place; 5] = [
    Place {
        name: "unknown field, refused",
        body: |payload| format!(r#"{{"x":{payload}}}"#),
        status: 400,
    },
    Place {
        name: "unknown field, called",
        body: |payload| {
            format!(r#"{{"model":"speak","input":"Hi.","voice":"troy","x":{payload}}}"#)
        },
        status: 200,
    },
    Place {
        name: "input, refused",
        body: |payload| format!(r#"{{"model":"speak","input":{payload},"voice":"troy"}}"#),
        status: 400,
    },
    Place {
        name: "speed, refused",
        body: |payload| {
            format!(r#"{{"model":"speak","input":"Hi.","voice":"troy","speed":{payload}}}"#)
        },
        status: 400,
    },
    Place {
        name: "member of voice, called",
        body: |payload| {
            format!(r#"{{"model":"speak","input":"Hi.","voice":{{"id":"troy","x":{payload}}}}}"#)
        },
        status: 200,
    },
];

/// Sends `body` to the speech endpoint, held by the test the whole time,
/// and returns the status of the answer and the most memory held above what
/// was held before the request was handed over.
async fn measure(service: &TowerToHyperService<Router>, body: &str) -> (u16, usize) {
    let bytes = Bytes::from(body.to_owned());
    let request = Request::post(SPEECH)
        .header(header::AUTHORIZATION, format!("Bearer {KEY}"))
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CONTENT_LENGTH, bytes.len())
        .body(Body::from(bytes.clone()))
        .unwrap();
    let before = ALLOCATOR.current_usage();
    ALLOCATOR.reset_peak_usage();
    let response = service.call(request).await.unwrap();
    let status = response.status().as_u16();
    to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let peak = ALLOCATOR.peak_usage().saturating_sub(before);
    drop(bytes);
    (status, peak)
}

/// No body of 5 MiB, wherever the shape sits in it, takes 4 times its size.
#[tokio::test]
async fn a_speech_body_takes_less_than_four_times_its_size() {
    let provider = speaking(Duration::ZERO).await;
    let text = gateway(&provider.uri(), 8 * 1024 * 1024, "");
    let state = state(&text, &secrets()).await;
    let service = TowerToHyperService::new(app(state));

    let mut too_much = Vec::new();
    for shape in &SHAPES {
        let payload = (shape.payload)();
        for place in &PLACES {
            let body = (place.body)(&payload);
            let (status, peak) = measure(&service, &body).await;
            let times = peak as f64 / body.len() as f64;
            println!(
                "{:<22} {:<26} {:>9} bytes {times:>5.2}x",
                shape.name, place.name, peak
            );
            if status != place.status {
                too_much.push(format!("{} / {}: status {status}", shape.name, place.name));
            }
            if peak >= LIMIT_IN_BODIES * body.len() {
                too_much.push(format!("{} / {}: {times:.2}x", shape.name, place.name));
            }
        }
    }
    assert!(too_much.is_empty(), "{too_much:#?}");
}
