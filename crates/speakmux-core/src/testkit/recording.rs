use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

use bytes::Bytes;
use serde::{Deserialize, Serialize};

use crate::speech::Credential;

/// The lowest and highest numbers that are HTTP statuses.
const STATUS_RANGE: std::ops::RangeInclusive<u16> = 100..=599;

/// One recorded provider response.
///
/// On disk it is two files in the provider's `recordings/` folder:
/// `<name>.json` describes the response (`name`, `status`, `headers`,
/// `body_file` and, when there is one, `note`) and `<name>.body` holds the
/// body, byte for byte.
///
/// Its `Debug` output gives the length of the body, not the body.
#[derive(Clone, PartialEq, Eq)]
pub struct Recording {
    /// The file stem, for example `stt_sync` or `error_auth`. Only ASCII
    /// letters, digits, `_` and `-` are allowed.
    pub name: String,
    /// The HTTP status the provider answered with.
    pub status: u16,
    /// Response headers as `(name, value)` pairs. [`save`] stores only the
    /// allowed ones.
    pub headers: Vec<(String, String)>,
    /// The response body.
    pub body: Bytes,
    /// Free text about the recording, for example that it was built from a
    /// documented response shape and not captured. Most recordings have none.
    pub note: Option<String>,
}

impl fmt::Debug for Recording {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Recording")
            .field("name", &self.name)
            .field("status", &self.status)
            .field("headers", &self.headers)
            .field("body", &format_args!("{} bytes", self.body.len()))
            .field("note", &self.note)
            .finish()
    }
}

/// The content of `<name>.json`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Description {
    name: String,
    status: u16,
    headers: Vec<(String, String)>,
    body_file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

/// Reads the recording `name` from `dir`.
///
/// # Errors
///
/// Returns an error of kind `NotFound` when `<name>.json` or `<name>.body` is
/// missing, `InvalidInput` when `name` is not a valid recording name, and
/// `InvalidData` when the description is not valid JSON of the expected shape,
/// names another recording or body file, or holds a status outside 100 to
/// 599. Any other I/O error is returned as it is.
pub fn load(dir: &Path, name: &str) -> io::Result<Recording> {
    check_name(name)?;
    let text = fs::read_to_string(dir.join(format!("{name}.json")))?;
    let description: Description = serde_json::from_str(&text)
        .map_err(|error| invalid_data(format!("{name}.json is not a recording: {error}")))?;
    if description.name != name {
        return Err(invalid_data(format!(
            "{name}.json describes the recording `{}`",
            description.name
        )));
    }
    if description.body_file != body_file(name) {
        return Err(invalid_data(format!(
            "{name}.json names the body file `{}`, expected `{}`",
            description.body_file,
            body_file(name)
        )));
    }
    if !STATUS_RANGE.contains(&description.status) {
        return Err(invalid_data(format!(
            "{name}.json holds the status {}, which is not an HTTP status",
            description.status
        )));
    }
    let body = fs::read(dir.join(&description.body_file))?;
    Ok(Recording {
        name: description.name,
        status: description.status,
        headers: description.headers,
        body: Bytes::from(body),
        note: description.note,
    })
}

/// Writes `recording` to `dir` as `<name>.json` and `<name>.body`, creating
/// the folder when needed and replacing an earlier recording of that name.
///
/// Only the response headers `content-type` and `retry-after`, and those whose
/// name starts with `x-ratelimit-`, are stored, with the name in lower case.
/// Every other header is dropped, so a cookie, a request id or an account id
/// in a header never reaches the repository.
///
/// Nothing is written when what would be stored holds `secret`, the
/// credential the response was obtained with: a provider may repeat a key in
/// an error message. The body, the note and the values of the stored headers
/// are searched for it as plain text. The body is otherwise stored as it is,
/// so the caller must still check that it holds nothing else that is private.
///
/// # Errors
///
/// Returns an error of kind `InvalidInput` when the name is empty or holds a
/// character other than an ASCII letter, a digit, `_` or `-`, when the status
/// is outside 100 to 599, or when `secret` is empty and so cannot be looked
/// for. Returns an error of kind `InvalidData` when the body, the note or a
/// stored header holds the secret; the message says where and never repeats
/// the secret. Returns the underlying I/O error when the folder cannot be
/// created or a file cannot be written.
pub fn save(dir: &Path, recording: &Recording, secret: &Credential) -> io::Result<()> {
    let name = recording.name.as_str();
    check_name(name)?;
    if !STATUS_RANGE.contains(&recording.status) {
        return Err(invalid_input(format!(
            "{} is not an HTTP status",
            recording.status
        )));
    }
    let description = Description {
        name: name.to_owned(),
        status: recording.status,
        headers: allowed_headers(&recording.headers),
        body_file: body_file(name),
        note: recording.note.clone(),
    };
    check_secret(&description, &recording.body, secret.expose())?;
    let mut text = serde_json::to_string_pretty(&description).map_err(io::Error::other)?;
    text.push('\n');
    fs::create_dir_all(dir)?;
    fs::write(dir.join(&description.body_file), &recording.body)?;
    fs::write(dir.join(format!("{name}.json")), text)
}

/// The response headers that may be stored, with their names in lower case.
pub(super) fn allowed_headers(headers: &[(String, String)]) -> Vec<(String, String)> {
    headers
        .iter()
        .map(|(name, value)| (name.to_ascii_lowercase(), value.clone()))
        .filter(|(name, _)| is_allowed_header(name))
        .collect()
}

/// Fails when a part of the recording that would be stored holds `secret`.
fn check_secret(description: &Description, body: &[u8], secret: &str) -> io::Result<()> {
    if secret.is_empty() {
        return Err(invalid_input(
            "the secret to look for is empty, so the recording cannot be checked".to_owned(),
        ));
    }
    let in_header = description
        .headers
        .iter()
        .any(|(_, value)| value.contains(secret));
    let in_note = description
        .note
        .as_deref()
        .is_some_and(|note| note.contains(secret));
    let in_body = body
        .windows(secret.len())
        .any(|window| window == secret.as_bytes());
    let place = match (in_body, in_header, in_note) {
        (true, _, _) => "its body",
        (_, true, _) => "a stored header",
        (_, _, true) => "its note",
        (false, false, false) => return Ok(()),
    };
    Err(invalid_data(format!(
        "the recording `{}` holds the credential in {place}; nothing was saved",
        description.name
    )))
}

/// Whether a response header, named in lower case, may be stored.
fn is_allowed_header(name: &str) -> bool {
    name == "content-type" || name == "retry-after" || name.starts_with("x-ratelimit-")
}

fn body_file(name: &str) -> String {
    format!("{name}.body")
}

pub(super) fn check_name(name: &str) -> io::Result<()> {
    let plain = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if plain {
        Ok(())
    } else {
        Err(invalid_input(format!(
            "`{name}` is not a recording name: use ASCII letters, digits, `_` and `-`"
        )))
    }
}

fn invalid_input(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

pub(super) fn invalid_data(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
