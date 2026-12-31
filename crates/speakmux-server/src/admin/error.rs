//! The error answers of the admin API: the OpenAI error shape, as the public
//! API answers, with codes of their own.

use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::json;

/// What went wrong with a request to the admin API.
///
/// A `config_changed` answer adds the file's version now, as `version`, and
/// a `config_has_problems` answer every problem, one line each, as
/// `problems`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminError {
    /// The request needs a signed-in admin and has no running session.
    NotSignedIn,
    /// The password is not the admin password.
    WrongPassword,
    /// The setup code is wrong, used or past its hour.
    SetupCodeInvalid,
    /// The admin password is set already, so setup is over.
    AlreadySetUp,
    /// No admin password is set yet: setup comes first.
    NotSetUp,
    /// A request that changes something lacks `X-Speakmux-Request: 1`, or
    /// does not come from the gateway's own page.
    ForbiddenOrigin,
    /// The request comes from another computer, or through a proxy, and
    /// `allow_remote` is off.
    NotLocal,
    /// Too many failed tries, or too many passwords under check; the next try
    /// is taken after `retry_after` seconds.
    TooManyTries {
        /// The seconds to wait.
        retry_after: u64,
    },
    /// The new password breaks a rule; the message says which.
    WeakPassword(&'static str),
    /// The body cannot be read as the endpoint expects.
    InvalidRequest,
    /// A value of the query is not one the endpoint takes; the field names
    /// which.
    InvalidQuery(&'static str),
    /// No endpoint of the admin API has this path.
    NotFound,
    /// The usage log keeps no request with this number: it never existed,
    /// or it was removed as old.
    NoSuchRequest,
    /// The store failed.
    Store,
    /// The configuration file has changed since the page read it; its
    /// version now.
    ConfigChanged(String),
    /// The configuration that a change, a reload or an undo would apply
    /// has problems, one line each; nothing was applied.
    ConfigProblems(Vec<String>),
    /// A change finds nothing to change, or a key is not written as one;
    /// the message says which.
    InvalidChange(String),
    /// The gateway does not run from a configuration file it can reload.
    NotReloadable,
    /// There is no earlier version to go back to.
    NoBackup,
    /// The configuration files could not be read or written.
    Files,
    /// The name of an access key or a cloned voice is empty, too long or has a control
    /// character.
    KeyName,
    /// Another access key has the name, without regard to case.
    KeyNameTaken,
    /// The store keeps as many access keys as it may.
    TooManyKeys,
    /// No access key has the number.
    NoSuchKey,
    /// Another cloned voice of the service has the name, without regard to
    /// case.
    VoiceNameTaken,
    /// The store keeps as many cloned voices as it may.
    TooManyVoices,
    /// No cloned voice has the number.
    NoSuchVoice,
    /// The request does not say that the speaker agreed to the voice.
    SpeakerNotAgreed,
    /// No service that the request could mean makes a voice from a
    /// recording; the message says more.
    NoCloning(&'static str),
    /// The service does not take a recording in this format; the message
    /// says which it takes.
    ClipFormat(String),
    /// The recording is too short or too long for the service; the message
    /// says what it takes.
    ClipLength(String),
    /// The service made no voice; the message says why.
    CloningFailed(String),
    /// speakmux offers no speech model with the name.
    NoSuchModel,
    /// The licence that was agreed to is not the one of the model.
    LicenseNotAgreed,
    /// This speakmux was built without the speech library.
    NoLocalSpeech,
    /// A file of a model could not be deleted; the message says which.
    ModelFiles(String),
    /// The key of a `speakmux` command is not the one of this run.
    WrongCommandKey,
    /// The endpoint is for the `speakmux` commands, not for the page.
    CommandsOnly,
}

impl AdminError {
    /// The status, the `type`, the code and the message of the answer.
    fn parts(&self) -> (StatusCode, &'static str, &'static str, &'static str) {
        use StatusCode as S;
        const AUTH: &str = "authentication_error";
        const PERMISSION: &str = "permission_error";
        const INVALID: &str = "invalid_request_error";
        match self {
            Self::NotSignedIn => (
                S::UNAUTHORIZED,
                AUTH,
                "not_signed_in",
                "sign in to the web page first",
            ),
            Self::WrongPassword => (
                S::UNAUTHORIZED,
                AUTH,
                "wrong_password",
                "the password is not the admin password",
            ),
            Self::SetupCodeInvalid => (
                S::FORBIDDEN,
                PERMISSION,
                "setup_code_invalid",
                "the setup link is wrong, used or older than an hour; `speakmux web` gives a new \
                 one",
            ),
            Self::AlreadySetUp => (
                S::CONFLICT,
                INVALID,
                "already_set_up",
                "the admin password is set already; sign in instead",
            ),
            Self::NotSetUp => (
                S::CONFLICT,
                INVALID,
                "not_set_up",
                "no admin password is set yet; `speakmux web` gives the link to choose one",
            ),
            Self::ForbiddenOrigin => (
                S::FORBIDDEN,
                PERMISSION,
                "forbidden_origin",
                "a change must come from the gateway's own web page",
            ),
            Self::NotLocal => (
                S::FORBIDDEN,
                PERMISSION,
                "admin_not_local",
                "the admin API answers only this computer, called as localhost or a loopback \
                 address and not through a proxy; `allow_remote` in `[admin]` opens it to others",
            ),
            Self::TooManyTries { .. } => (
                S::TOO_MANY_REQUESTS,
                "rate_limit_error",
                "too_many_tries",
                "too many failed tries; wait before the next one",
            ),
            Self::WeakPassword(message) => (S::BAD_REQUEST, INVALID, "weak_password", message),
            Self::InvalidRequest => (
                S::BAD_REQUEST,
                INVALID,
                "invalid_request",
                "the request body is not what this endpoint takes",
            ),
            Self::InvalidQuery(_) => (
                S::BAD_REQUEST,
                INVALID,
                "invalid_request",
                "a value of the query is not one this endpoint takes",
            ),
            Self::NotFound => (
                S::NOT_FOUND,
                INVALID,
                "not_found",
                "no endpoint of the admin API has this path",
            ),
            Self::NoSuchRequest => (
                S::NOT_FOUND,
                INVALID,
                "not_found",
                "the usage log keeps no request with this number",
            ),
            Self::Store => (
                S::INTERNAL_SERVER_ERROR,
                "api_error",
                "store_error",
                "the gateway could not read or write its store; its log says why",
            ),
            Self::ConfigChanged(_) => (
                S::CONFLICT,
                INVALID,
                "config_changed",
                "the configuration file has changed since the page read it; reload it from the \
                 file, then make the change again",
            ),
            Self::ConfigProblems(_) => (
                S::UNPROCESSABLE_ENTITY,
                INVALID,
                "config_has_problems",
                "the configuration would have problems, so nothing was changed",
            ),
            Self::InvalidChange(_) => (
                S::UNPROCESSABLE_ENTITY,
                INVALID,
                "invalid_change",
                "the change cannot be made",
            ),
            Self::NotReloadable => (
                S::CONFLICT,
                INVALID,
                "not_reloadable",
                "settings can be changed here only while the gateway runs from a configuration \
                 file",
            ),
            Self::NoBackup => (
                S::NOT_FOUND,
                INVALID,
                "no_backup",
                "there is no earlier version of the configuration to go back to",
            ),
            Self::Files => (
                S::INTERNAL_SERVER_ERROR,
                "api_error",
                "config_write_failed",
                "the gateway could not read or write its configuration files; its log says why",
            ),
            Self::KeyName => (
                S::BAD_REQUEST,
                INVALID,
                "invalid_name",
                "a name has 1 to 60 characters, none of them a control character",
            ),
            Self::KeyNameTaken => (
                S::CONFLICT,
                INVALID,
                "name_taken",
                "another access key has this name; choose another",
            ),
            Self::TooManyKeys => (
                S::CONFLICT,
                INVALID,
                "too_many_keys",
                "there are 100 access keys already; delete one that is not used first",
            ),
            Self::NoSuchKey => (
                S::NOT_FOUND,
                INVALID,
                "not_found",
                "no access key has this number",
            ),
            Self::VoiceNameTaken => (
                S::CONFLICT,
                INVALID,
                "name_taken",
                "another cloned voice of this service has this name; choose another",
            ),
            Self::TooManyVoices => (
                S::CONFLICT,
                INVALID,
                "too_many_voices",
                "there are 100 cloned voices already; delete one that is not used first",
            ),
            Self::NoSuchVoice => (
                S::NOT_FOUND,
                INVALID,
                "not_found",
                "no cloned voice has this number",
            ),
            Self::SpeakerNotAgreed => (
                S::CONFLICT,
                INVALID,
                "speaker_not_agreed",
                "a voice is made only when the person in the recording agreed to it: send \
                 `speaker_agreed` as `true`",
            ),
            Self::NoCloning(message) => (S::UNPROCESSABLE_ENTITY, INVALID, "no_cloning", message),
            Self::ClipFormat(_) => (
                S::BAD_REQUEST,
                INVALID,
                "unsupported_format",
                "the service does not take a recording in this format",
            ),
            Self::ClipLength(_) => (
                S::BAD_REQUEST,
                INVALID,
                "clip_length",
                "the recording is too short or too long for the service",
            ),
            Self::CloningFailed(_) => (
                S::BAD_GATEWAY,
                "api_error",
                "cloning_failed",
                "the service made no voice from the recording",
            ),
            Self::NoSuchModel => (
                S::NOT_FOUND,
                INVALID,
                "not_found",
                "speakmux offers no model with this name for this computer; `speakmux model list` \
                 shows them",
            ),
            Self::LicenseNotAgreed => (
                S::CONFLICT,
                INVALID,
                "license_not_agreed",
                "a model is downloaded only once its licence is agreed to: send its name as \
                 `license`",
            ),
            Self::NoLocalSpeech => (
                S::CONFLICT,
                INVALID,
                "no_local_speech",
                "this speakmux was built without speech on this computer; build it with \
                 `--features local-speech`",
            ),
            Self::ModelFiles(_) => (
                S::INTERNAL_SERVER_ERROR,
                "api_error",
                "model_files_failed",
                "the files of the model could not be deleted",
            ),
            Self::WrongCommandKey => (
                S::UNAUTHORIZED,
                AUTH,
                "wrong_command_key",
                "the key of the command is not the one this gateway made when it started",
            ),
            Self::CommandsOnly => (
                S::FORBIDDEN,
                PERMISSION,
                "commands_only",
                "this is for the `speakmux` commands only",
            ),
        }
    }

    /// The code of the answer, as its body writes it.
    #[must_use]
    pub fn code(&self) -> &'static str {
        self.parts().2
    }
}

impl IntoResponse for AdminError {
    fn into_response(self) -> Response {
        let (status, kind, code, message) = self.parts();
        let param = match self {
            Self::WeakPassword(_) | Self::WrongPassword => Some("password"),
            Self::SetupCodeInvalid => Some("code"),
            Self::InvalidQuery(param) => Some(param),
            Self::KeyName | Self::KeyNameTaken | Self::VoiceNameTaken => Some("name"),
            Self::SpeakerNotAgreed => Some("speaker_agreed"),
            Self::NoCloning(_) => Some("service"),
            Self::ClipFormat(_) | Self::ClipLength(_) => Some("file"),
            Self::LicenseNotAgreed => Some("license"),
            _ => None,
        };
        let message = match &self {
            Self::InvalidChange(message)
            | Self::ModelFiles(message)
            | Self::ClipFormat(message)
            | Self::ClipLength(message)
            | Self::CloningFailed(message) => message.as_str(),
            Self::ConfigProblems(problems) => problems.first().map_or(message, String::as_str),
            _ => message,
        };
        let mut body = json!({
            "error": { "message": message, "type": kind, "param": param, "code": code }
        });
        match &self {
            Self::ConfigChanged(version) => body["version"] = json!(version),
            Self::ConfigProblems(problems) => body["problems"] = json!(problems),
            _ => {}
        }
        let mut response = (status, Json(body)).into_response();
        if let Self::TooManyTries { retry_after } = self
            && let Ok(value) = HeaderValue::from_str(&retry_after.to_string())
        {
            response.headers_mut().insert(header::RETRY_AFTER, value);
        }
        response
    }
}
