//! What the admin API keeps while the gateway runs: the store, the setup
//! code, the failures of sign-in and the file the configuration came from.

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use speakmux_core::config::Listen;
use speakmux_providers::cloned::ClonedVoices;
use speakmux_store::{SESSION_HASH_BYTES, SessionLimits, Store, StoreError};
use tokio::sync::Notify;
use tokio::time::Instant;

use super::cloned_voices;
use super::command::Commands;
use super::hashing::Hashing;
use super::local_models::LocalModels;
use super::secret;
use super::slow::{Attempt, Limiter};
use crate::access::AccessKeys;

/// How long a setup code may be used.
pub const SETUP_CODE_LIFETIME: Duration = Duration::from_secs(3_600);

/// How long a session lasts: 12 hours without use, and 7 days in all.
pub const SESSION_LIMITS: SessionLimits = SessionLimits {
    idle: 12 * 3_600,
    absolute: 7 * 24 * 3_600,
};

/// The path of the page that takes a setup code.
const SETUP_PAGE: &str = "/setup";

/// The admin API's own state. Cloning it is cheap: the clones share one
/// value.
#[derive(Clone)]
pub struct Admin(Arc<Shared>);

struct Shared {
    store: Arc<Store>,
    access_keys: AccessKeys,
    cloned_voices: ClonedVoices,
    local_models: LocalModels,
    allow_remote: bool,
    config_path: Option<PathBuf>,
    setup: Mutex<Option<Setup>>,
    limiter: Mutex<Limiter>,
    /// What lets the commands call this gateway, once it listens.
    commands: Mutex<Option<Commands>>,
    /// Told when a command asks the gateway to stop.
    stop: Notify,
    hashing: Hashing,
}

/// A setup code that may still be used: its hash, and until when.
struct Setup {
    hash: [u8; SESSION_HASH_BYTES],
    until: Instant,
}

impl Setup {
    /// What is kept of `code`, made now.
    fn of(code: &str) -> Self {
        Self {
            hash: secret::hash(code),
            until: Instant::now() + SETUP_CODE_LIFETIME,
        }
    }
}

/// What [`Admin::open`] gives: the admin state, and the setup code while no
/// admin password is set.
pub struct Opened {
    /// The admin state.
    pub admin: Admin,
    /// A setup code that may be used once within an hour, when no admin
    /// password is set yet. Show it to whoever runs the gateway, in the
    /// link of [`setup_link`], and nowhere else.
    pub setup_code: Option<String>,
}

impl Admin {
    /// The admin state over `store`. `allow_remote` is the switch of
    /// `[admin]`, and `config_path` the file the configuration came from,
    /// which the problems endpoint reads again.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] when the store cannot say whether a
    /// password is set, which access keys are on or which cloned voices there are, and [`StoreError::Open`] when the system gives no
    /// random bytes for a setup code.
    pub fn open(
        store: Store,
        allow_remote: bool,
        config_path: Option<PathBuf>,
    ) -> Result<Opened, StoreError> {
        Self::open_with(store, allow_remote, config_path, LocalModels::default())
    }

    /// [`open`](Self::open), with the speech models of this computer that
    /// `local_models` offers.
    ///
    /// # Errors
    ///
    /// As [`open`](Self::open).
    pub fn open_with(
        store: Store,
        allow_remote: bool,
        config_path: Option<PathBuf>,
        local_models: LocalModels,
    ) -> Result<Opened, StoreError> {
        let setup_code = if store.password()?.is_none() {
            let code = secret::setup_code().ok_or_else(|| StoreError::Open {
                path: store.path().to_owned(),
                source: std::io::Error::other("the system gave no random bytes for a setup code"),
            })?;
            Some(code)
        } else {
            None
        };
        let setup = setup_code.as_deref().map(Setup::of);
        let store = Arc::new(store);
        let access_keys = AccessKeys::load(Arc::clone(&store))?;
        let cloned_voices = cloned_voices::load(&store)?;
        let admin = Self(Arc::new(Shared {
            store,
            access_keys,
            cloned_voices,
            local_models,
            allow_remote,
            config_path,
            setup: Mutex::new(setup),
            limiter: Mutex::new(Limiter::default()),
            commands: Mutex::new(None),
            stop: Notify::new(),
            hashing: Hashing::default(),
        }));
        Ok(Opened { admin, setup_code })
    }

    /// Lets the `speakmux` commands of the user who runs this gateway call
    /// its admin API, now that it listens on `address`: gives the key they
    /// send. Write it only where that user
    /// alone can read it. A second call makes a new key and ends the first.
    /// `None` when the system gives no random bytes.
    #[must_use]
    pub fn take_commands(&self, address: SocketAddr) -> Option<String> {
        let (key, commands) = Commands::new(address)?;
        *lock(&self.0.commands) = Some(commands);
        Some(key)
    }

    /// Completes when a command has asked the gateway to stop, now or
    /// before.
    pub async fn stop_asked(&self) {
        self.0.stop.notified().await;
    }

    /// Completes [`stop_asked`](Self::stop_asked).
    pub(crate) fn ask_to_stop(&self) {
        self.0.stop.notify_one();
    }

    /// What lets the commands in, once the gateway takes them.
    pub(crate) fn commands(&self) -> Option<Commands> {
        *lock(&self.0.commands)
    }

    /// A new setup code in place of the last one, or `None` when the system
    /// gives no random bytes. Only while no admin password is set.
    pub(crate) fn new_setup_code(&self) -> Option<String> {
        let code = secret::setup_code()?;
        *lock(&self.0.setup) = Some(Setup::of(&code));
        Some(code)
    }

    /// Stops the downloads of speech models, which would hold up the end of the
    /// program, and keeps what came of them for the next time.
    pub fn halt_downloads(&self) {
        self.0.local_models.halt();
    }

    /// The store.
    pub(crate) fn store(&self) -> Arc<Store> {
        Arc::clone(&self.0.store)
    }

    /// The access keys of apps.
    pub(crate) fn access_keys(&self) -> &AccessKeys {
        &self.0.access_keys
    }

    /// The voices made from a recording.
    pub(crate) fn cloned_voices(&self) -> &ClonedVoices {
        &self.0.cloned_voices
    }

    /// The speech models of this computer.
    pub(crate) fn local_models(&self) -> &LocalModels {
        &self.0.local_models
    }

    /// Whether the admin API answers other computers.
    pub(crate) fn allow_remote(&self) -> bool {
        self.0.allow_remote
    }

    /// The configuration file, when the gateway was started from one.
    pub(crate) fn config_path(&self) -> Option<&PathBuf> {
        self.0.config_path.as_ref()
    }

    /// The bound on the password hashes that run at one time.
    pub(crate) fn hashing(&self) -> &Hashing {
        &self.0.hashing
    }

    /// Whether `code` is the setup code and may still be used. A wrong one
    /// counts as a failed try of `address`.
    ///
    /// # Errors
    ///
    /// Returns the seconds `address` must wait before its next try, without
    /// looking at `code`, after too many failed ones.
    pub(crate) fn check_setup_code(&self, address: IpAddr, code: &str) -> Result<bool, u64> {
        let mut limiter = lock(&self.0.limiter);
        let now = Instant::now();
        limiter.check(address, now, || {
            lock(&self.0.setup).as_ref().is_some_and(|setup| {
                now < setup.until
                    && secret::is_hex(code, secret::SETUP_CODE_BYTES)
                    && secret::matches(code, &setup.hash)
            })
        })
    }

    /// Forgets the setup code: it has been used.
    pub(crate) fn end_setup(&self) {
        *lock(&self.0.setup) = None;
    }

    /// The seconds `address` must wait before it may try to sign in or set
    /// up, or `None` when it may try now.
    pub(crate) fn wait(&self, address: IpAddr) -> Option<u64> {
        let mut limiter = lock(&self.0.limiter);
        limiter.wait(address, Instant::now())
    }

    /// Counts a sign-in of `address` as failed until
    /// [`succeeded`](Self::succeeded) takes it back.
    ///
    /// # Errors
    ///
    /// Returns the seconds `address` must wait, and counts nothing, when it
    /// may not try now.
    pub(crate) fn reserve(&self, address: IpAddr) -> Result<Attempt, u64> {
        // The time is read under the lock, so that the counts are in order.
        let mut limiter = lock(&self.0.limiter);
        limiter.reserve(address, Instant::now())
    }

    /// Takes back the count of `attempt`, which was right, and forgets the
    /// failed tries of its address.
    pub(crate) fn succeeded(&self, attempt: Attempt) {
        lock(&self.0.limiter).succeeded(attempt);
    }

    /// Starts the wait after `attempt`, which was wrong.
    pub(crate) fn wrong(&self, attempt: &Attempt) {
        let mut limiter = lock(&self.0.limiter);
        limiter.wrong(attempt, Instant::now());
    }

    /// Forgets the failed tries of `address`.
    pub(crate) fn forget(&self, address: IpAddr) {
        lock(&self.0.limiter).forget(address);
    }
}

impl std::fmt::Debug for Admin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Admin")
            .field("store", &self.0.store.path())
            .field("allow_remote", &self.0.allow_remote)
            .finish_non_exhaustive()
    }
}

/// The link that opens the setup page of a gateway listening on `listen`
/// with `code`. The code is in the fragment, which a browser never sends,
/// so it reaches no log line and no `Referer`. An address that stands for
/// every interface is written as `localhost`, which a browser can open.
#[must_use]
pub fn setup_link(listen: &Listen, code: &str) -> String {
    let address = listen.addr();
    let host = if address.ip().is_unspecified() {
        "localhost".to_owned()
    } else if address.is_ipv6() {
        format!("[{}]", address.ip())
    } else {
        address.ip().to_string()
    };
    format!("http://{host}:{}{SETUP_PAGE}#code={code}", address.port())
}

/// The lock of `mutex`. Each use is one short change that leaves the value
/// whole, so a panic of another holder left nothing half done.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
