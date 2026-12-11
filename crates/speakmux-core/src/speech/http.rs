use std::sync::Once;

use super::{ErrorKind, ProviderError};

static CRYPTO_PROVIDER: Once = Once::new();

/// Builds the HTTP client that goes into a
/// [`ProviderContext`](super::ProviderContext), with reqwest's default
/// settings.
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
    http_client_from(reqwest::Client::builder())
}

/// Builds an HTTP client from a builder the caller has configured, for example
/// with a timeout or a proxy.
///
/// It installs the crypto provider as [`http_client`] does, for the same
/// reason, and then builds the client.
///
/// # Errors
///
/// Returns a [`ProviderError`] of kind [`ErrorKind::Transport`] when reqwest
/// cannot build the client from `builder`. The message does not repeat
/// reqwest's own text, so nothing set on the builder (a proxy address, a
/// header) can leak through it.
pub fn http_client_from(builder: reqwest::ClientBuilder) -> Result<reqwest::Client, ProviderError> {
    install_crypto_provider();
    builder
        .build()
        .map_err(|_| ProviderError::new(ErrorKind::Transport, "the HTTP client could not be built"))
}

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
