//! The ids in an answer of server-sent events.
//!
//! An event stream names the call in many of its events, and repeats an id
//! from one to the next, so the rule for a JSON body, that an id occurs
//! exactly once, does not fit. Here every string field whose name says that
//! it holds an id is replaced wherever it stands after that name.

use bytes::Bytes;
use serde_json::Value;
use speakmux_core::testkit::Recording;

use super::{PLACEHOLDER, content_types, places_of};

/// Data that ends a stream and is no JSON.
const DONE: &str = "[DONE]";

/// Why an event stream is not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EventRefusal {
    /// The body is not UTF-8, or the data of an event is not JSON.
    Unreadable,
    /// A field that holds an id is neither a string nor null.
    WrongType,
    /// An id is not in the body as it was read, for example because it is
    /// written there with a JSON escape.
    Missing,
}

/// Whether the content type of `recording` is an event stream.
pub(crate) fn says_events(recording: &Recording) -> bool {
    content_types(recording).any(|said| said.starts_with("text/event-stream"))
}

/// The data of every event of `recording`, in order.
///
/// # Errors
///
/// [`EventRefusal::Unreadable`] when one cannot be read.
pub(crate) fn data_of(recording: &Recording) -> Result<Vec<Value>, EventRefusal> {
    std::str::from_utf8(&recording.body)
        .map_err(|_| EventRefusal::Unreadable)?
        .lines()
        .filter_map(|line| line.strip_prefix("data:"))
        .map(str::trim)
        .filter(|data| *data != DONE)
        .map(|data| serde_json::from_str(data).map_err(|_| EventRefusal::Unreadable))
        .collect()
}

/// `recording`, an event stream, with every id replaced by zeros of the same
/// length, and the names of the fields that held one, each once. No other
/// byte changes.
///
/// # Errors
///
/// An [`EventRefusal`], and the recording must then not be saved.
pub(crate) fn without_ids(recording: Recording) -> Result<(Recording, Vec<String>), EventRefusal> {
    let mut ids = Vec::new();
    for data in data_of(&recording)? {
        find_ids(&data, &mut ids)?;
    }
    let mut body = recording.body.to_vec();
    let mut replaced: Vec<String> = Vec::new();
    for (name, id) in ids {
        if id.bytes().all(|byte| byte == PLACEHOLDER) {
            continue;
        }
        body = field_with_zeros(&body, &name, &id)?;
        if !replaced.contains(&name) {
            replaced.push(name);
        }
    }
    let recording = Recording {
        body: Bytes::from(body),
        ..recording
    };
    Ok((recording, replaced))
}

/// Adds every id in `value` to `found`, with its field's name, each pair
/// once.
fn find_ids(value: &Value, found: &mut Vec<(String, String)>) -> Result<(), EventRefusal> {
    match value {
        Value::Array(items) => items.iter().try_for_each(|item| find_ids(item, found)),
        Value::Object(fields) => fields.iter().try_for_each(|(name, value)| {
            if !holds_an_id(name) {
                return find_ids(value, found);
            }
            match value {
                Value::Null => Ok(()),
                Value::String(id) => {
                    let pair = (name.clone(), id.clone());
                    if !found.contains(&pair) {
                        found.push(pair);
                    }
                    Ok(())
                }
                _ => Err(EventRefusal::WrongType),
            }
        }),
        _ => Ok(()),
    }
}

/// Whether a field called `name` holds an id of the call, or a token that
/// goes on with it.
fn holds_an_id(name: &str) -> bool {
    name == "id" || name.ends_with("_id") || name.ends_with("_token")
}

/// `body` with the string `value` replaced by zeros of the same length
/// wherever it is what the field `name` holds.
///
/// # Errors
///
/// [`EventRefusal::Missing`] when it is nowhere.
pub(crate) fn field_with_zeros(
    body: &[u8],
    name: &str,
    value: &str,
) -> Result<Vec<u8>, EventRefusal> {
    let name = format!("\"{name}\"");
    let written = format!("\"{value}\"");
    let places: Vec<usize> = places_of(body, written.as_bytes())
        .filter(|&start| {
            let before = body[..start].trim_ascii_end();
            before
                .strip_suffix(b":")
                .is_some_and(|before| before.trim_ascii_end().ends_with(name.as_bytes()))
        })
        .collect();
    if places.is_empty() {
        return Err(EventRefusal::Missing);
    }
    let mut body = body.to_vec();
    for start in places {
        body[start + 1..start + 1 + value.len()].fill(PLACEHOLDER);
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;
    use speakmux_core::testkit::Recording;

    use super::{EventRefusal, says_events, without_ids};

    fn stream(body: &str) -> Recording {
        Recording {
            name: "tts_stream".to_owned(),
            status: 200,
            headers: vec![(
                "content-type".to_owned(),
                "text/event-stream; charset=utf-8".to_owned(),
            )],
            body: Bytes::copy_from_slice(body.as_bytes()),
            note: None,
        }
    }

    #[test]
    fn every_id_is_replaced_wherever_its_field_holds_it() {
        let recording = stream(concat!(
            "event: a\ndata: {\"event_id\":\"1\",\"interaction\":{\"id\": \"v1_x\",\"n\":\"1\"}}\n\n",
            "event: b\ndata: {\"event_id\":\"2\",\"x\":[{\"id\":\"v1_x\"}],\"data\":\"v1_x1\"}\n\n",
            "data: [DONE]\n\n",
        ));
        assert!(says_events(&recording));

        let (cleaned, replaced) = without_ids(recording).unwrap();

        assert_eq!(
            cleaned.body,
            concat!(
                "event: a\ndata: {\"event_id\":\"0\",\"interaction\":{\"id\": \"0000\",\"n\":\"1\"}}\n\n",
                "event: b\ndata: {\"event_id\":\"0\",\"x\":[{\"id\":\"0000\"}],\"data\":\"v1_x1\"}\n\n",
                "data: [DONE]\n\n",
            )
        );
        assert_eq!(replaced, ["event_id", "id"]);
        assert_eq!(without_ids(cleaned.clone()), Ok((cleaned, vec![])));
    }

    #[test]
    fn what_cannot_be_cleaned_is_refused() {
        let cases = [
            ("data: not json\n\n", EventRefusal::Unreadable),
            ("data: {\"id\":7}\n\n", EventRefusal::WrongType),
            ("data: {\"id\":\"a\\u0062\"}\n\n", EventRefusal::Missing),
        ];
        for (body, refusal) in cases {
            assert_eq!(without_ids(stream(body)), Err(refusal), "{body}");
        }
    }
}
