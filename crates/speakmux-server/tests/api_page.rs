//! The API page, `docs/api.md`: its tables of the error codes, the response
//! headers and the speech formats, and its list of endpoints, say what the
//! code does.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use axum::response::IntoResponse;
use speakmux_core::config::MAX_LANGUAGE_CODE_LENGTH;
use speakmux_core::speech::AudioFormat;
use speakmux_server::HEALTH;
use speakmux_server::error::{ApiError, Code};
use speakmux_server::headers::{HIDDEN_MODEL, MAX_ATTEMPTS_LENGTH};
use speakmux_server::log::HIDDEN_LANGUAGE;
use speakmux_server::metrics::METRICS;
use speakmux_server::models::MODELS;
use speakmux_server::realtime::REALTIME;
use speakmux_server::stt::TRANSCRIPTIONS;
use speakmux_server::tts::SPEECH;
use speakmux_server::voices::VOICES;

use crate::server_common::{KEY, Running, client, config, env};

mod server_common;

const PAGE: &str = include_str!("../../../docs/api.md");

/// The headers of the page that the server sets by a name of HTTP, not by
/// one of its own.
const STANDARD: [&str; 12] = [
    "allow",
    "cache-control",
    "connection",
    "content-encoding",
    "content-security-policy",
    "content-type",
    "etag",
    "referrer-policy",
    "retry-after",
    "vary",
    "www-authenticate",
    "x-content-type-options",
];

/// The cells of every row of the table whose first heading is `heading`,
/// without backticks around a cell.
fn table(heading: &str) -> Vec<Vec<String>> {
    let page = PAGE.replace("\r\n", "\n");
    let start = format!("\n| {heading} |");
    assert_eq!(page.matches(&start).count(), 1, "one table of {heading}");
    let (_, after) = page.split_once(&start).unwrap();
    after
        .lines()
        .skip(2)
        .take_while(|line| line.starts_with('|'))
        .map(|line| {
            let row = line.trim_start_matches('|').trim_end_matches('|');
            let cells = row.split('|');
            cells
                .map(|cell| cell.trim().trim_matches('`').to_owned())
                .collect()
        })
        .collect()
}

/// Every header name the source of the server writes itself.
fn own_headers(dir: &Path) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            names.extend(own_headers(&path));
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        let literals = source.split("HeaderName::from_static(\"").skip(1);
        names.extend(literals.map(|rest| rest.split('"').next().unwrap().to_owned()));
    }
    names
}

#[test]
fn the_error_table_is_the_table_of_the_code() {
    let rows = table("Code");
    let documented: Vec<Vec<&str>> = rows
        .iter()
        .map(|row| row.iter().take(3).map(String::as_str).collect())
        .collect();
    let statuses: Vec<String> = Code::ALL
        .iter()
        .map(|code| code.status().as_u16().to_string())
        .collect();
    let built: Vec<Vec<&str>> = Code::ALL
        .iter()
        .zip(&statuses)
        .map(|(code, status)| vec![code.as_str(), status.as_str(), code.kind()])
        .collect();

    assert_eq!(documented, built);
    for row in &rows {
        assert_eq!(row.len(), 5, "{row:?}");
        assert!(row.iter().all(|cell| !cell.is_empty()), "{row:?}");
    }
}

#[test]
fn the_header_table_names_every_header_of_the_server() {
    let documented: Vec<String> = table("Header")
        .iter()
        .map(|row| row[0].to_ascii_lowercase())
        .collect();
    let mut built = own_headers(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
    assert!(built.len() >= 6, "the source names its headers: {built:?}");
    built.extend(STANDARD.map(str::to_owned));

    assert_eq!(documented.iter().cloned().collect::<BTreeSet<_>>(), built);
    assert_eq!(documented.len(), built.len(), "each header once");
    for code in Code::ALL {
        for name in ApiError::of(code).into_response().headers().keys() {
            assert!(built.contains(name.as_str()), "{code:?}: {name}");
        }
    }
    assert!(PAGE.contains(&format!("at most {MAX_ATTEMPTS_LENGTH} bytes")));
    assert!(PAGE.contains(&format!("`{HIDDEN_MODEL}`")));
    assert!(PAGE.contains(&format!("`{HIDDEN_LANGUAGE}`")));
    assert!(PAGE.contains(&format!("at most {MAX_LANGUAGE_CODE_LENGTH} characters")));
}

/// The name of every field in the tables of `text` that say which fields are
/// required, each with whether it always is.
fn fields(text: &str) -> BTreeSet<(String, bool)> {
    text.lines()
        .map(|line| line.trim_start_matches("//! "))
        .skip_while(|line| !line.contains("| Required |"))
        .filter_map(|line| line.strip_prefix("| `"))
        .filter_map(|row| {
            let (name, rest) = row.split_once("` | ")?;
            let required = rest.to_ascii_lowercase().starts_with("yes");
            Some((name.to_owned(), required))
        })
        .collect()
}

/// The fields of the two `POST` endpoints are those the documentation of
/// the code gives, and the same ones are required.
#[test]
fn the_field_tables_are_those_of_the_code() {
    let section = |path: &str| {
        let (_, after) = PAGE.split_once(&format!("\n## `POST {path}`")).unwrap();
        // The table of fields ends where the notes on it begin.
        after.split("\n- ").next().unwrap()
    };
    let clip = fields(section(TRANSCRIPTIONS));
    let speech = fields(section(SPEECH));

    assert_eq!(clip, fields(include_str!("../src/stt.rs")));
    assert_eq!(speech, fields(include_str!("../src/tts.rs")));
    assert!(speech.contains(&("voice".to_owned(), false)));
}

#[test]
fn the_format_table_gives_the_media_type_of_every_format() {
    let documented: Vec<(String, String)> =
        table("`response_format` | `Content-Type` of the answer")
            .iter()
            .map(|row| (row[0].clone(), row[1].split('`').next().unwrap().to_owned()))
            .collect();
    let built: Vec<(String, String)> = AudioFormat::ALL
        .iter()
        .map(|format| (format.extension().to_owned(), format.mime().to_owned()))
        .collect();

    assert_eq!(documented, built);
}

/// The examples of the voices endpoint have the members its answer has, for
/// a model named directly and for a chain.
#[tokio::test]
async fn the_examples_of_the_voices_have_the_members_of_the_answer() {
    let (_, after) = PAGE.split_once("\n## `GET /v1/audio/voices`").unwrap();
    let section = after.split("\n## ").next().unwrap();
    let examples: Vec<BTreeSet<String>> = section
        .split("```json")
        .skip(1)
        .map(|rest| members(&rest[..rest.find("```").unwrap()]))
        .collect();
    let text = config(
        "[providers.local]\nkind = \"openai_compatible\"\nbase_url = \"http://127.0.0.1:9/v1\"\n\
         credentials = [\"env:ZQ_A\"]\ntts_models = [\"m\"]\n\n\
         [chains.speak]\nkind = \"tts\"\ndeadline_ms = 20000\n\n\
         [[chains.speak.steps]]\ntargets = [\"local/m\"]\n",
    );
    let server = Running::start_with(&text, &env(&[("ZQ_A", "zq-key")])).await;

    let mut answers = Vec::new();
    for model in ["local/m", "speak"] {
        let url = server.url(&format!("{VOICES}?model={model}"));
        let response = client().get(url).bearer_auth(KEY).send().await.unwrap();
        answers.push(members(&response.text().await.unwrap()));
    }

    assert_eq!(examples, answers);
    server.stop().await.unwrap();
}

/// The names of the members of the JSON object `text`.
fn members(text: &str) -> BTreeSet<String> {
    let value: serde_json::Value = serde_json::from_str(text).unwrap();
    value.as_object().unwrap().keys().cloned().collect()
}

/// The page lists the endpoints of the code, each with a section of its own,
/// and the server answers each of them by the method the page gives.
#[tokio::test]
async fn the_page_lists_the_endpoints_the_server_answers() {
    let endpoints = [
        ("POST", TRANSCRIPTIONS),
        ("POST", SPEECH),
        ("GET", REALTIME),
        ("GET", MODELS),
        ("GET", VOICES),
        ("GET", HEALTH),
        ("GET", METRICS),
    ];
    let mut named: Vec<String> = endpoints
        .iter()
        .map(|(method, path)| format!("`{method} {path}`"))
        .collect();
    // A provider's own API, by any method; it has tests of its own.
    named.insert(5, "`/passthrough/{provider}/...`".to_owned());
    let listed: Vec<String> = table("Endpoint")
        .iter()
        .map(|row| {
            let (name, _) = row[0].split_once("](#").unwrap();
            name.trim_start_matches('[').to_owned()
        })
        .collect();
    let sections: Vec<&str> = PAGE
        .lines()
        .filter_map(|line| line.strip_prefix("## "))
        .filter(|title| title.starts_with('`'))
        .collect();
    assert_eq!(listed, named);
    assert_eq!(sections, named);

    let server = Running::start(&config("[metrics]\nenabled = true\n")).await;
    for (method, path) in endpoints {
        let request = client()
            .request(method.parse().unwrap(), server.url(path))
            .bearer_auth(KEY);
        let status = request.send().await.unwrap().status().as_u16();
        assert!(
            ![401, 404, 405].contains(&status),
            "{method} {path}: {status}"
        );
    }
    server.stop().await.unwrap();
}

/// The page's types are generated by these names: two calls with one name
/// would share the types of one of them.
#[test]
fn every_call_of_the_admin_api_has_a_name_of_its_own() {
    let api = serde_json::to_value(speakmux_server::admin::openapi()).unwrap();
    let mut names = BTreeSet::new();
    for (path, calls) in api["paths"].as_object().unwrap() {
        for call in calls.as_object().unwrap().values() {
            if let Some(name) = call["operationId"].as_str() {
                assert!(names.insert(name.to_owned()), "{name}: {path}");
            }
        }
    }
    assert!(names.len() > 20);
}
