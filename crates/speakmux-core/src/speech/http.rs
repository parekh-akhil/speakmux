use std::sync::Once;

use reqwest::redirect::Policy;

use super::{ErrorKind, ProviderError};

static CRYPTO_PROVIDER: Once = Once::new();

/// The most redirects a provider's client follows, all of them within one
/// server.
const MAX_REDIRECTS: usize = 10;

/// Builds an HTTP client that goes into a
/// [`ProviderContext`](super::ProviderContext): [`provider_client`] with
/// nothing set, so it uses the proxy the environment names, when it names
/// one. The clients of a configuration, with its proxies, are
/// [`Clients`](crate::outbound::Clients).
///
/// Use this instead of `reqwest::Client::new()` or
/// `reqwest::Client::builder().build()`. speakmux builds reqwest without a
/// built-in TLS crypto provider, and reqwest then panics while building a
/// client, even one used for plain HTTP only, unless a rustls crypto provider
/// has been installed for the process. This function installs the `ring`
/// provider first, once per process. When the application has already
/// installed a provider, that one is kept.
///
/// # Errors
///
/// Returns a [`ProviderError`] of kind [`ErrorKind::Transport`] when reqwest
/// cannot build the client, for example when the system's TLS root
/// certificates cannot be loaded.
pub fn http_client() -> Result<reqwest::Client, ProviderError> {
    provider_client(reqwest::Client::builder())
}

/// Builds the client that calls providers from a builder the caller has
/// configured, for example with a proxy.
///
/// It follows a redirect only to the server that sent it: the same scheme,
/// host and port. reqwest leaves `Authorization` out of a request to another
/// server, but not a header of a provider's own that holds a key, such as
/// `x-goog-api-key`. A redirect to another server is the answer, which an
/// adapter reports as an error of the provider.
///
/// # Errors
///
/// As [`http_client_from`].
pub fn provider_client(builder: reqwest::ClientBuilder) -> Result<reqwest::Client, ProviderError> {
    http_client_from(builder.redirect(Policy::custom(|attempt| {
        let same_server = attempt
            .previous()
            .last()
            .is_some_and(|previous| previous.origin() == attempt.url().origin());
        if !same_server {
            attempt.stop()
        } else if attempt.previous().len() > MAX_REDIRECTS {
            attempt.error(TooManyRedirects)
        } else {
            attempt.follow()
        }
    })))
}

/// Builds the client of calls that an app makes to a provider's own API
/// through the gateway, from a builder the caller has configured. It follows
/// no redirect at all: where such a call goes is the app's to say, and a
/// redirect must not take a key along.
///
/// # Errors
///
/// As [`http_client_from`].
pub fn pass_through_client(
    builder: reqwest::ClientBuilder,
) -> Result<reqwest::Client, ProviderError> {
    http_client_from(builder.redirect(Policy::none()))
}

/// A server that redirects without end.
#[derive(Debug, thiserror::Error)]
#[error("too many redirects")]
struct TooManyRedirects;

/// Builds an HTTP client from a builder the caller has configured, for example
/// with a timeout.
///
/// It installs the crypto provider as [`http_client`] does, for the same
/// reason, and then builds the client.
///
/// # Errors
///
/// Returns a [`ProviderError`] of kind [`ErrorKind::Transport`] when reqwest
/// cannot build the client from `builder`. The message does not repeat
/// reqwest's own text, so nothing set on the builder (a proxy address, a
/// header) can leak through it. It says so when the system has no root
/// certificates, as in a container without the package `ca-certificates`.
pub fn http_client_from(builder: reqwest::ClientBuilder) -> Result<reqwest::Client, ProviderError> {
    install_crypto_provider();
    builder
        .build()
        .map_err(|error| ProviderError::new(ErrorKind::Transport, not_built(&error)))
}

/// Why a client could not be built, as far as it can be said without the
/// text of `error`.
fn not_built(error: &(dyn std::error::Error + 'static)) -> &'static str {
    let mut cause = Some(error);
    while let Some(error) = cause {
        // What rustls-platform-verifier says when it finds none.
        if error.to_string().contains("CA certificates") {
            return NO_CERTIFICATES;
        }
        cause = error.source();
    }
    "the HTTP client could not be built"
}

/// The message for a system without root certificates.
const NO_CERTIFICATES: &str = "this system has no root certificates, which check that a provider \
     is who it says it is: install the package `ca-certificates`";

fn install_crypto_provider() {
    CRYPTO_PROVIDER.call_once(|| {
        // rustls deprecates this constructor because ring has no post-quantum
        // key exchange; it is still the only way to select the ring provider.
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        // An error means a provider is already installed, which is what we want.
        let _ = provider.install_default();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, thiserror::Error)]
    #[error("builder error for http://user:pass@proxy")]
    struct Outer(#[source] rustls::Error);

    #[test]
    fn a_system_without_certificates_is_named_and_nothing_else_is_repeated() {
        let none = rustls::Error::General("No CA certificates were loaded from the system".into());
        assert_eq!(not_built(&Outer(none)), NO_CERTIFICATES);
        let other = rustls::Error::General("something else".into());
        assert_eq!(
            not_built(&Outer(other)),
            "the HTTP client could not be built"
        );
    }
}
