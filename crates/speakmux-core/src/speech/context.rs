use std::fmt;

use secrecy::{ExposeSecret, SecretString};

/// A provider secret. It has no `Display` or `Serialize` implementation and its
/// `Debug` output hides the value; [`Credential::expose`] is the only way to
/// read it.
#[derive(Clone)]
pub struct Credential(SecretString);

impl Credential {
    /// Wraps a secret, without the whitespace around it.
    ///
    /// A key read from an environment file or a configuration file often
    /// comes with a space or a line end after it, which is never part of the
    /// key. It is removed here, so the value that is stored is the value that
    /// goes on the wire, and the value that is looked for when an error
    /// message or a recording is checked for the credential. Whitespace
    /// inside the value is kept. A value of whitespace only becomes empty.
    pub fn new(value: String) -> Self {
        Self(SecretString::from(value.trim()))
    }

    /// The secret itself. Call it only where the value goes on the wire.
    pub fn expose(&self) -> &str {
        self.0.expose_secret()
    }
}

impl fmt::Debug for Credential {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Credential(..)")
    }
}

/// What an adapter is built from: a prepared HTTP client and its credential.
/// Authentication is the adapter's job, so it builds its own requests.
///
/// Its `Debug` output leaves the HTTP client out, because a client prints its
/// default headers and those can hold a key.
#[derive(Clone)]
pub struct ProviderContext {
    /// The HTTP client to send requests with. Build it with
    /// [`http_client`](super::http_client).
    pub http: reqwest::Client,
    /// The credential for this provider.
    pub credential: Credential,
}

impl ProviderContext {
    /// A context from an HTTP client and the provider's credential.
    ///
    /// Build a context with this function and not with a struct literal: a
    /// field added later then does not break the code that builds one.
    pub fn new(http: reqwest::Client, credential: Credential) -> Self {
        Self { http, credential }
    }
}

impl fmt::Debug for ProviderContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProviderContext")
            .field("credential", &self.credential)
            .finish_non_exhaustive()
    }
}
