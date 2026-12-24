//! The admin API inside a program, with no address of its own.
//!
//! A `speakmux` command changes the settings of a gateway that runs through
//! its admin API. While none runs, the command answers itself: [`Inside`] is
//! the same application with the same checks, called without a network. So
//! there is one way to change settings, whoever asks.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, Bytes, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{Method, Request, StatusCode, header};
use speakmux_core::config::SecretSource;
use tower::ServiceExt as _;

use crate::admin::{ADMIN_API, Admin};
use crate::{Checked, ServeError, app};

/// The address the calls come from: this computer.
const HERE: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);

/// The admin API of a gateway that does not run.
pub struct Inside {
    app: Router,
    key: String,
}

impl Inside {
    /// The admin API of `admin` for `checked`, with `env` for the variables
    /// it names. It logs no usage, and asks the providers for their voices only
    /// with `voices`. Make sure that no gateway runs with the same files
    /// meanwhile.
    ///
    /// # Errors
    ///
    /// Returns [`ServeError::Refused`] when a chain cannot be built, or when
    /// the system gives no random bytes.
    pub async fn open(
        checked: Checked,
        admin: Admin,
        env: Arc<dyn SecretSource + Send + Sync>,
        voices: bool,
    ) -> Result<Self, ServeError> {
        let key = admin
            .take_commands(HERE)
            .ok_or_else(|| ServeError::Refused {
                problems: vec!["the system gave no random bytes".to_owned()],
            })?;
        let state = checked
            .with_admin(admin)
            .reloads_with(env)
            .inside(voices)
            .ready()
            .await?;
        Ok(Self {
            app: app(state),
            key,
        })
    }

    /// The answer to `method path` of the admin API with the JSON `body`.
    pub async fn call(
        &self,
        method: Method,
        path: &str,
        body: Option<Vec<u8>>,
    ) -> (StatusCode, Bytes) {
        let request = Request::builder()
            .method(method)
            .uri(format!("{ADMIN_API}{path}"))
            .header(header::HOST, HERE.ip().to_string())
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::AUTHORIZATION, format!("Bearer {}", self.key))
            .extension(ConnectInfo(HERE))
            .body(body.map_or_else(Body::empty, Body::from));
        // Only a path that is not one makes a request that cannot be built.
        let Ok(request) = request else {
            return (StatusCode::BAD_REQUEST, Bytes::new());
        };
        let Ok(answer) = self.app.clone().oneshot(request).await;
        let status = answer.status();
        // The whole answer is in memory already.
        let body = to_bytes(answer.into_body(), usize::MAX).await;
        (status, body.unwrap_or_default())
    }
}

impl std::fmt::Debug for Inside {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Inside").finish_non_exhaustive()
    }
}
