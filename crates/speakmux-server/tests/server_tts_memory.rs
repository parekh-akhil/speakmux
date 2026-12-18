//! The memory one speech request takes. This test binary has its own
//! allocator, which counts the bytes held at each moment; the test measures
//! the most that a request of 5 MiB holds above what the test held before
//! it, from the body buffer of the gateway to the answer or the call to the
//! provider. The request is made in process, without a socket, so the count
//! does not depend on timing; and the test is the only one in this binary.
//! The provider of the calls reads and throws away what it is sent, so that
//! no copy of the request is counted that a real provider would not make.
//! Each body is sent in one piece and in pieces of about 10 KB, as a
//! connection delivers it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;
mod server_speech;

use std::convert::Infallible;
use std::pin::Pin;
use std::task::{Context, Poll};

use axum::Router;
use axum::body::{Body, Bytes, to_bytes};
use axum::http::{Request, header};
use hyper::body::{Body as HttpBody, Frame};
use hyper::service::Service;
use hyper_util::service::TowerToHyperService;
use peak_alloc::PeakAlloc;
use server_common::{KEY, state};
use server_replay::{gateway, secrets};
use server_speech::{SPEECH, recorded_audio};
use speakmux_server::app;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

#[global_allocator]
static ALLOCATOR: PeakAlloc = PeakAlloc;

/// The size of each body, and the most a request may hold above what was
/// held before it, as a multiple of that size. Measured, of the bodies
/// below: a long member name with escapes sent in pieces takes 5.95 times
/// (the buffer the body is read into as it grows, the name as the parser
/// decodes it, and a copy of it); a plain long `input` that is spoken takes
/// 5.00 times (the text held by the request, a copy of it for the call, and
/// the JSON for the provider, written in a buffer that doubles); every other
/// body takes less. The limit is just above the worst.
const BODY: usize = 5 * 1024 * 1024;
const MOST_IN_BODIES: f64 = 6.5;
/// The size of the pieces of a body that arrives in pieces.
const PIECE: usize = 10_200;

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

/// Lists inside lists, just deeper than 2 MiB: the memory the parser keeps
/// for the open brackets then doubles, and is at its largest for the size.
fn nested_past_a_doubling() -> String {
    let depth = 2 * 1024 * 1024 + 1;
    format!("{}{}", "[".repeat(depth), "]".repeat(depth))
}

/// Objects inside objects, as deep as the body allows.
fn nested_objects() -> String {
    let depth = BODY / 7 - 2;
    format!("{}1{}", r#"{"a":"#.repeat(depth), "}".repeat(depth))
}

const SHAPES: [Shape; 5] = [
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
        name: "lists just past a doubling",
        payload: nested_past_a_doubling,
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

/// A text of `BODY` bytes less what the rest of the body takes, with the
/// escape `\n` after every `every` bytes when `every` is not 0.
fn long_text(every: usize) -> String {
    let length = BODY - 100;
    if every == 0 {
        return "a".repeat(length);
    }
    let mut text = String::with_capacity(length);
    while text.len() < length - every {
        text.push_str(&"a".repeat(every));
        text.push_str(r"\n");
    }
    text
}

/// A body made of one long string, written in the place a test wants, and
/// the status of its answer.
struct Long {
    name: &'static str,
    body: fn(&str) -> String,
    every: usize,
    status: u16,
}

const LONGS: [Long; 7] = [
    Long {
        name: "long language, called",
        body: |text| {
            format!(r#"{{"model":"speak","input":"Hi.","voice":"troy","language":"{text}"}}"#)
        },
        every: 0,
        status: 200,
    },
    Long {
        name: "long voice, called",
        body: |text| format!(r#"{{"model":"speak","input":"Hi.","voice":"{text}"}}"#),
        every: 0,
        status: 200,
    },
    Long {
        name: "plain input, called",
        body: |text| format!(r#"{{"model":"speak","input":"{text}","voice":"troy"}}"#),
        every: 0,
        status: 200,
    },
    Long {
        name: "input with escapes, refused",
        body: |text| format!(r#"{{"model":"speak","input":"{text}","voice":"troy","speed":9}}"#),
        every: 10_000,
        status: 400,
    },
    Long {
        name: "plain unknown name",
        body: |text| format!(r#"{{"{text}":1}}"#),
        every: 0,
        status: 400,
    },
    Long {
        name: "unknown name with escapes",
        body: |text| format!(r#"{{"{text}":1}}"#),
        every: 10_000,
        status: 400,
    },
    Long {
        name: "long text in an unknown field",
        body: |text| format!(r#"{{"x":"{text}"}}"#),
        every: 0,
        status: 400,
    },
];

/// A body that arrives in pieces of [`PIECE`] bytes.
struct Pieces {
    bytes: Bytes,
}

impl HttpBody for Pieces {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        if self.bytes.is_empty() {
            return Poll::Ready(None);
        }
        let size = PIECE.min(self.bytes.len());
        let piece = self.bytes.split_to(size);
        Poll::Ready(Some(Ok(Frame::data(piece))))
    }
}

/// A provider that answers every request with the recorded audio and
/// holds no more of what it is sent than a few KB. Returns its address.
async fn discarding_provider() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let audio = recorded_audio();
    tokio::spawn(async move {
        loop {
            let (stream, _) = listener.accept().await.unwrap();
            tokio::spawn(discard(stream, audio.clone()));
        }
    });
    format!("http://{address}")
}

/// Reads a request from `stream` without keeping its body, and answers it
/// with `audio`.
async fn discard(mut stream: TcpStream, audio: Vec<u8>) {
    let mut head = Vec::new();
    let mut buffer = [0_u8; 8192];
    let (length, mut rest) = loop {
        let read = stream.read(&mut buffer).await.unwrap();
        assert_ne!(read, 0, "the request ended inside its head");
        head.extend_from_slice(&buffer[..read]);
        if let Some(end) = head.windows(4).position(|window| window == b"\r\n\r\n") {
            let text = String::from_utf8_lossy(&head[..end]).to_ascii_lowercase();
            let length: usize = text
                .split("content-length:")
                .nth(1)
                .and_then(|rest| rest.split("\r\n").next())
                .and_then(|value| value.trim().parse().ok())
                .expect("the request has a Content-Length");
            break (length, head.len() - end - 4);
        }
    };
    while rest < length {
        let read = stream.read(&mut buffer).await.unwrap();
        assert_ne!(read, 0, "the body ended early");
        rest += read;
    }
    let answer = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: audio/wav\r\ncontent-length: {}\r\n\
         connection: close\r\n\r\n",
        audio.len()
    );
    stream.write_all(answer.as_bytes()).await.unwrap();
    stream.write_all(&audio).await.unwrap();
    stream.shutdown().await.unwrap();
}

/// Sends `body` to the speech endpoint, in one piece or in pieces, held by
/// the test the whole time, and returns the status of the answer and the most
/// memory held above what was held before the request was handed over.
async fn measure(
    service: &TowerToHyperService<Router>,
    body: &str,
    in_pieces: bool,
) -> (u16, usize) {
    let bytes = Bytes::from(body.to_owned());
    let sent = if in_pieces {
        Body::new(Pieces {
            bytes: bytes.clone(),
        })
    } else {
        Body::from(bytes.clone())
    };
    let request = Request::post(SPEECH)
        .header(header::AUTHORIZATION, format!("Bearer {KEY}"))
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CONTENT_LENGTH, bytes.len())
        .body(sent)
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

/// Sends `body` both ways and notes in `report` what is over the limit.
async fn check(
    service: &TowerToHyperService<Router>,
    name: &str,
    body: &str,
    status: u16,
    report: &mut Report,
) {
    for in_pieces in [false, true] {
        let (got, peak) = measure(service, body, in_pieces).await;
        let times = peak as f64 / body.len() as f64;
        let how = if in_pieces { "pieces" } else { "one piece" };
        println!("{name:<50} {how:<9} {peak:>10} bytes {times:>5.2}x");
        report.worst = report.worst.max(times);
        if got != status {
            report.wrong.push(format!("{name} ({how}): status {got}"));
        }
        if times >= MOST_IN_BODIES {
            report.wrong.push(format!("{name} ({how}): {times:.2}x"));
        }
    }
}

/// What the bodies of the test came to.
struct Report {
    worst: f64,
    wrong: Vec<String>,
}

/// No body of 5 MiB, whatever it holds and however it arrives, takes
/// [`MOST_IN_BODIES`] times its size.
#[tokio::test]
async fn a_speech_body_takes_less_than_six_and_a_half_times_its_size() {
    let provider = discarding_provider().await;
    let text = gateway(&provider, 8 * 1024 * 1024, "");
    let state = state(&text, &secrets()).await;
    let service = TowerToHyperService::new(app(state));
    let mut report = Report {
        worst: 0.0,
        wrong: Vec::new(),
    };

    for shape in &SHAPES {
        let payload = (shape.payload)();
        for place in &PLACES {
            let name = format!("{} / {}", shape.name, place.name);
            let body = (place.body)(&payload);
            check(&service, &name, &body, place.status, &mut report).await;
        }
    }
    for long in &LONGS {
        let body = (long.body)(&long_text(long.every));
        check(&service, long.name, &body, long.status, &mut report).await;
    }

    println!("worst: {:.2}x", report.worst);
    assert!(report.wrong.is_empty(), "{:#?}", report.wrong);
}
