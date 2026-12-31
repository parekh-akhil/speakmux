//! The commands that try the gateway and look at its use: `models`, `voices`,
//! `say`, `transcribe` and `usage`. They call what the web page's Speak,
//! Listen and Usage call.

use std::io::Read as _;
use std::path::Path;
use std::process::ExitCode;

use reqwest::header::HeaderMap;
use reqwest::multipart::{Form, Part};
use reqwest::{Method, Response};
use serde_json::{Value, json};
use speakmux_server::admin::{
    PLAYGROUND_MODELS, PLAYGROUND_SPEECH, PLAYGROUND_TRANSCRIPTIONS, PLAYGROUND_VOICES,
};
use url::form_urlencoded;

use crate::ask;
use crate::gateway::Gateway;
use crate::outcome::{pretty, run as run_command, say as print};
use crate::running::now;

/// The route that speaks when no model is named.
const TTS: &str = "default-tts";

/// The route that writes down when no model is named.
const STT: &str = "default-stt";

/// The formats of speech, each the end of a file name.
const FORMATS: [&str; 8] = ["wav", "mp3", "flac", "ogg", "opus", "webm", "m4a", "pcm"];

/// Prints what an app may name as its model.
pub fn models(config: &Path, as_json: bool) -> ExitCode {
    run_command(async {
        let list = Gateway::open(config).await?.get(PLAYGROUND_MODELS).await?;
        print(&if as_json {
            pretty(&list)
        } else {
            models_text(&list)
        });
        Ok(ExitCode::SUCCESS)
    })
}

fn models_text(list: &Value) -> String {
    let text = [("stt", "Speech to text"), ("tts", "Text to speech")].map(|(side, shown)| {
        let names: Vec<String> = of_side(list, side)
            .map(|name| format!("\n  {name}"))
            .collect();
        if names.is_empty() {
            format!("{shown}\n  none yet")
        } else {
            format!("{shown}{}", names.concat())
        }
    });
    text.join("\n\n")
}

/// The names of the models in `list` that serve `side`, routes first.
fn of_side<'a>(list: &'a Value, side: &'a str) -> impl Iterator<Item = &'a str> {
    let serves = move |model: &&Value| {
        let kinds = model["speakmux"]["kinds"].as_array();
        kinds.is_some_and(|kinds| kinds.iter().any(|kind| kind == side))
    };
    let models = list["data"].as_array().into_iter().flatten();
    models
        .filter(serves)
        .filter_map(|model| model["id"].as_str())
}

/// Prints the voices of `model`, by default those of [`TTS`].
pub fn voices(config: &Path, model: Option<&str>, as_json: bool) -> ExitCode {
    run_command(async {
        let gateway = Gateway::open_with_voices(config).await?;
        let model = named(&gateway, model, TTS, "tts").await?;
        let query: String = form_urlencoded::Serializer::new(String::new())
            .append_pair("model", &model)
            .finish();
        let list = gateway.get(&format!("{PLAYGROUND_VOICES}?{query}")).await?;
        print(&if as_json {
            pretty(&list)
        } else {
            voices_text(&model, &list)
        });
        Ok(ExitCode::SUCCESS)
    })
}

fn voices_text(model: &str, list: &Value) -> String {
    let mut lines: Vec<String> = Vec::new();
    for alias in list["aliases"].as_array().into_iter().flatten() {
        let alias = alias.as_str().unwrap_or_default();
        lines.push(format!("  {alias}  (your own name for a voice)"));
    }
    for item in list["data"].as_array().into_iter().flatten() {
        match item["voices"].as_array() {
            // A route: the voices of each of its targets.
            Some(voices) if voices.is_empty() => {}
            Some(voices) => {
                let target = item["target"].as_str().unwrap_or_default();
                lines.push(format!("\nFrom {target}"));
                lines.extend(voices.iter().map(voice_line));
            }
            None => lines.push(voice_line(item)),
        }
    }
    if lines.is_empty() {
        return format!("{model} lists no voices. Name one that its provider has.");
    }
    format!("Voices of {model}\n{}", lines.join("\n"))
}

fn voice_line(voice: &Value) -> String {
    let id = voice["id"].as_str().unwrap_or_default();
    let name = voice["name"].as_str().filter(|name| *name != id);
    let languages = voice["languages"].as_array().into_iter().flatten();
    let more: Vec<&str> = name
        .into_iter()
        .chain(languages.filter_map(Value::as_str))
        .collect();
    if more.is_empty() {
        format!("  {id}")
    } else {
        format!("  {id}  ({})", more.join(", "))
    }
}

/// The model to use for `side`: `given`, or the route `usual` when there is
/// one.
async fn named(
    gateway: &Gateway,
    given: Option<&str>,
    usual: &str,
    side: &str,
) -> Result<String, String> {
    if let Some(model) = given {
        return Ok(model.to_owned());
    }
    let list = gateway.get(PLAYGROUND_MODELS).await?;
    let names: Vec<&str> = of_side(&list, side).collect();
    if names.contains(&usual) {
        return Ok(usual.to_owned());
    }
    Err(if names.is_empty() {
        "no provider serves this yet; `speakmux setup` adds one".to_owned()
    } else {
        format!(
            "there is no route `{usual}`, so name a model: {}",
            names.join(", ")
        )
    })
}

/// What `say` was given.
pub struct Spoken<'a> {
    pub text: &'a str,
    pub out: &'a Path,
    pub model: Option<&'a str>,
    pub voice: Option<&'a str>,
    pub language: Option<&'a str>,
}

/// Speaks a text into a file. The end of its name is the format.
pub fn say(config: &Path, spoken: &Spoken<'_>) -> ExitCode {
    run_command(async {
        let format = format_of(spoken.out)?;
        let text = if spoken.text == "-" {
            let mut text = String::new();
            std::io::stdin()
                .lock()
                .read_to_string(&mut text)
                .map_err(|error| format!("standard input could not be read: {error}"))?;
            text
        } else {
            spoken.text.to_owned()
        };
        let gateway = Gateway::running(config).await?;
        let model = named(&gateway, spoken.model, TTS, "tts").await?;
        let mut body = json!({ "model": model, "input": text, "response_format": format });
        for (key, value) in [("voice", spoken.voice), ("language", spoken.language)] {
            if let Some(value) = value {
                body[key] = value.into();
            }
        }
        let request = gateway
            .request(Method::POST, PLAYGROUND_SPEECH)?
            .json(&body);
        let answer = answered(request).await?;
        let how = how(answer.headers());
        let audio = answer
            .bytes()
            .await
            .map_err(|_| "the speech broke off, so nothing was saved".to_owned())?;
        std::fs::write(spoken.out, &audio)
            .map_err(|error| format!("{}: {error}", spoken.out.display()))?;
        print(&format!("Saved {}. {how}", spoken.out.display()));
        Ok(ExitCode::SUCCESS)
    })
}

/// The format that the name of the file `out` ends with.
fn format_of(out: &Path) -> Result<String, String> {
    let end = out
        .extension()
        .and_then(|end| end.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if FORMATS.contains(&end.as_str()) {
        return Ok(end);
    }
    Err(format!(
        "{}: end the name of the file with the format you want, one of .{}",
        out.display(),
        FORMATS.join(", .")
    ))
}

/// Writes down what is said in the file `clip`. The text goes to standard
/// output, and who answered to standard error.
pub fn transcribe(
    config: &Path,
    clip: &Path,
    model: Option<&str>,
    language: Option<&str>,
) -> ExitCode {
    run_command(async {
        let audio = std::fs::read(clip).map_err(|error| format!("{}: {error}", clip.display()))?;
        let name = clip.file_name().unwrap_or_default().to_string_lossy();
        let gateway = Gateway::running(config).await?;
        let model = named(&gateway, model, STT, "stt").await?;
        let mut form = Form::new()
            .part("file", Part::bytes(audio).file_name(name.into_owned()))
            .text("model", model)
            .text("response_format", "json");
        if let Some(language) = language {
            form = form.text("language", language.to_owned());
        }
        let request = gateway
            .request(Method::POST, PLAYGROUND_TRANSCRIPTIONS)?
            .multipart(form);
        let answer = answered(request).await?;
        let how = how(answer.headers());
        let found: Value = answer
            .json()
            .await
            .map_err(|_| "the answer broke off".to_owned())?;
        print(found["text"].as_str().unwrap_or_default().trim());
        ask::show(&format!("{how}\n"));
        Ok(ExitCode::SUCCESS)
    })
}

/// The answer to `request`, when it is a good one.
///
/// # Errors
///
/// What the gateway says is wrong, or that it stopped answering.
pub async fn answered(request: reqwest::RequestBuilder) -> Result<Response, String> {
    let answer = request
        .send()
        .await
        .map_err(|_| "the gateway stopped answering".to_owned())?;
    if answer.status().is_success() {
        return Ok(answer);
    }
    let status = answer.status();
    let tried = header(answer.headers(), "x-speakmux-attempts").unwrap_or_default();
    let body: Value = answer.json().await.unwrap_or_default();
    let error = &body["error"];
    let message = match (error["message"].as_str(), error["param"].as_str()) {
        (Some(_), Some("voice")) if error["code"] == "invalid_request" => {
            "name a voice with `--voice`; `speakmux voices` lists them".to_owned()
        }
        (Some(message), _) => message.to_owned(),
        (None, _) => format!("the gateway answered with status {}", status.as_u16()),
    };
    Err(if tried.is_empty() {
        message
    } else {
        format!("{message}\nTried: {tried}")
    })
}

fn header(headers: &HeaderMap, name: &str) -> Option<String> {
    headers.get(name)?.to_str().ok().map(str::to_owned)
}

/// Who answered, in what time and at what cost, from the headers of an
/// answer.
fn how(headers: &HeaderMap) -> String {
    let part = |name| header(headers, name).unwrap_or_else(|| "?".to_owned());
    let cost = match header(headers, "x-speakmux-cost-usd") {
        None => String::new(),
        Some(cost) if cost.parse() == Ok(0.0) => ", at no cost".to_owned(),
        Some(cost) => format!(", for about ${cost}"),
    };
    format!(
        "{}/{} answered in {} ms{cost}.",
        part("x-speakmux-provider"),
        part("x-speakmux-model"),
        part("x-speakmux-latency-ms")
    )
}

/// Prints how many requests the last `days` days had, and what they cost.
pub fn usage(config: &Path, days: u32, as_json: bool) -> ExitCode {
    run_command(async {
        let from = now().saturating_sub(u64::from(days) * 86_400);
        let gateway = Gateway::open(config).await?;
        let usage = gateway.get(&format!("/usage?from={from}")).await?;
        print(&if as_json {
            pretty(&usage)
        } else {
            usage_text(&usage, days)
        });
        Ok(ExitCode::SUCCESS)
    })
}

fn usage_text(usage: &Value, days: u32) -> String {
    let period = if days == 1 {
        "the last day".to_owned()
    } else {
        format!("the last {days} days")
    };
    let mut text = if usage["total"]["requests"] == 0 {
        format!("No request in {period}.")
    } else {
        let mut rows = vec![["", "Requests", "Failed", "Cost"].map(str::to_owned)];
        for group in usage["by_model"].as_array().into_iter().flatten() {
            let part = |key: &str| group[key].as_str().unwrap_or("?");
            let name = format!("{}/{}", part("service"), part("model"));
            rows.push(row(name, &group["sums"]));
        }
        rows.extend(unanswered(usage));
        rows.push(row("Total".to_owned(), &usage["total"]));
        format!("Use in {period}\n\n{}", table(&rows))
    };
    if usage["total"]["unpriced"]
        .as_u64()
        .is_some_and(|count| count > 0)
    {
        text.push_str(&format!(
            "\n\n{} of the requests have no known price, so the cost is higher.",
            usage["total"]["unpriced"]
        ));
    }
    let passed = usage["passed"].as_array().into_iter().flatten();
    let calls: u64 = passed.filter_map(|group| group["calls"].as_u64()).sum();
    if calls > 0 {
        let calls = if calls == 1 {
            "1 call".to_owned()
        } else {
            format!("{calls} calls")
        };
        text.push_str(&format!(
            "\n\nApps made {calls} to a provider's own API as well. What these cost is not known."
        ));
    }
    if usage["enabled"] == false {
        text.push_str("\n\nRequests are not logged now: `enabled` in `[usage]` is off.");
    }
    text
}

/// The row of the requests that no provider answered: those of the total that
/// no model has.
fn unanswered(usage: &Value) -> Option<[String; 4]> {
    let of_models = |key: &str| -> u64 {
        let groups = usage["by_model"].as_array().into_iter().flatten();
        groups.filter_map(|group| group["sums"][key].as_u64()).sum()
    };
    let left = |key: &str| {
        let total = usage["total"][key].as_u64().unwrap_or_default();
        total.saturating_sub(of_models(key))
    };
    let sums = json!({ "requests": left("requests"), "failures": left("failures") });
    (left("requests") > 0).then(|| row("not answered".to_owned(), &sums))
}

fn row(name: String, sums: &Value) -> [String; 4] {
    let cost = sums["spent_usd"].as_f64();
    [
        name,
        sums["requests"].to_string(),
        sums["failures"].to_string(),
        format!("${:.4}", cost.unwrap_or_default()),
    ]
}

/// `rows` in columns: the first to the left, the numbers to the right.
fn table(rows: &[[String; 4]]) -> String {
    let width = |column: usize| {
        let cells = rows.iter().map(|row| row[column].chars().count());
        cells.max().unwrap_or_default()
    };
    let widths = [0, 1, 2, 3].map(width);
    let lines: Vec<String> = rows
        .iter()
        .map(|[name, requests, failed, cost]| {
            format!(
                "  {name:<0$}  {requests:>1$}  {failed:>2$}  {cost:>3$}",
                widths[0], widths[1], widths[2], widths[3]
            )
        })
        .collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_the_file_is_the_format() {
        assert_eq!(format_of(Path::new("a/b.WAV")), Ok("wav".to_owned()));
        assert_eq!(format_of(Path::new("b.mp3")), Ok("mp3".to_owned()));
        for wrong in ["b", "b.txt", ".wav"] {
            assert!(format_of(Path::new(wrong)).is_err(), "{wrong}");
        }
    }

    #[test]
    fn use_is_a_table_with_a_total() {
        let sums = |requests: u32, cost: f64| json!({ "requests": requests, "failures": 1, "spent_usd": cost, "unpriced": 0 });
        let usage = json!({
            "enabled": true,
            "total": { "requests": 12, "failures": 2, "spent_usd": 0.5, "unpriced": 0 },
            "by_model": [
                { "service": "groq", "model": "zq", "sums": sums(11, 0.5) },
            ],
        });
        assert_eq!(
            usage_text(&usage, 7),
            "Use in the last 7 days\n\n\
             \x20               Requests  Failed     Cost\n\
             \x20 groq/zq             11       1  $0.5000\n\
             \x20 not answered         1       1  $0.0000\n\
             \x20 Total               12       2  $0.5000"
        );
        let none = json!({ "enabled": false, "total": { "requests": 0, "unpriced": 0 } });
        let text = usage_text(&none, 1);
        assert!(text.starts_with("No request in the last day."), "{text}");
        assert!(text.contains("not logged"), "{text}");

        let passed = json!({
            "total": { "requests": 0 },
            "passed": [{ "calls": 2 }, { "calls": 1 }],
        });
        assert!(usage_text(&passed, 1).contains("Apps made 3 calls to a provider's own API"));
    }
}
