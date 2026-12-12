//! Reads the fields out of a request, whatever shape its body has.

use serde_json::Value;
use url::form_urlencoded;

const LINE_END: &[u8] = b"\r\n";
const HEAD_END: &[u8] = b"\r\n\r\n";

/// The query pairs, then the fields of the body.
pub(super) fn of(query: Option<&str>, body: &[u8]) -> Vec<(String, String)> {
    let mut found = Vec::new();
    if let Some(query) = query {
        found.extend(pairs(query.as_bytes()));
    }
    if let Ok(json) = serde_json::from_slice::<Value>(body) {
        flatten("", &json, &mut found);
    } else if body.starts_with(b"--") {
        found.extend(multipart(body));
    } else if body.contains(&b'=') && std::str::from_utf8(body).is_ok() {
        found.extend(pairs(body));
    }
    found
}

fn pairs(encoded: &[u8]) -> impl Iterator<Item = (String, String)> {
    form_urlencoded::parse(encoded).map(|(name, value)| (name.into_owned(), value.into_owned()))
}

fn flatten(name: &str, value: &Value, found: &mut Vec<(String, String)>) {
    match value {
        Value::Null => {}
        Value::Bool(flag) => found.push((name.to_owned(), flag.to_string())),
        Value::Number(number) => found.push((name.to_owned(), number.to_string())),
        Value::String(text) => found.push((name.to_owned(), text.clone())),
        Value::Array(items) => {
            let item_name = format!("{name}[]");
            for item in items {
                flatten(&item_name, item, found);
            }
        }
        Value::Object(members) => {
            for (key, member) in members {
                let member_name = if name.is_empty() {
                    key.clone()
                } else {
                    format!("{name}.{key}")
                };
                flatten(&member_name, member, found);
            }
        }
    }
}

/// The text parts of a multipart form. The first line of the body is taken as
/// the boundary; a part with a file name, or one that is not UTF-8, is left
/// out.
fn multipart(body: &[u8]) -> Vec<(String, String)> {
    let Some(boundary_end) = find(body, LINE_END) else {
        return Vec::new();
    };
    let boundary = &body[..boundary_end];
    let separator = [LINE_END, boundary].concat();
    let mut found = Vec::new();
    let mut rest = &body[boundary_end..];
    while let Some(part_start) = rest.strip_prefix(LINE_END) {
        let Some(part_end) = find(part_start, &separator) else {
            break;
        };
        found.extend(text_part(&part_start[..part_end]));
        rest = &part_start[part_end + separator.len()..];
    }
    found
}

fn text_part(part: &[u8]) -> Option<(String, String)> {
    let head_end = find(part, HEAD_END)?;
    let head = std::str::from_utf8(&part[..head_end]).ok()?;
    if head.contains("filename=") {
        return None;
    }
    let (_, after) = head.split_once("name=\"")?;
    let (name, _) = after.split_once('"')?;
    let value = std::str::from_utf8(&part[head_end + HEAD_END.len()..]).ok()?;
    Some((name.to_owned(), value.to_owned()))
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}
