//! The access keys of apps, made on the web page and kept by the store.
//!
//! A key is `smx_` and 64 hexadecimal digits: 256 random bits from the
//! operating system. It is shown once, in the answer that makes it; the
//! store keeps its SHA-256, which is enough for a random key of that size
//! (a password hash is for passwords, which are guessed).
//!
//! While authentication is on, a request whose key is not one of
//! `[server.auth]` is checked against these: the hash of the key it sends
//! is compared, in constant time, with the hash of every key that is on.
//! The hashes are held in memory and read again from the store after each
//! change, so that a key turned off or deleted is refused from the next
//! request on.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use arc_swap::ArcSwap;
use sha2::{Digest, Sha256};
use speakmux_store::{ACCESS_KEY_HASH_BYTES, KeyHash, Store, StoreError};
use subtle::{Choice, ConditionallySelectable, ConstantTimeEq};

/// What every access key starts with, so that a key can be recognised in a
/// file or a scanner of leaked secrets.
pub const ACCESS_KEY_PREFIX: &str = "smx_";

/// The random bytes of an access key.
const RANDOM_BYTES: usize = 32;

/// How often the last use of a key is written, at most: once a minute.
const USE_NOTED_EVERY: u64 = 60;

/// The app that made a request: the access key's number, or the name of
/// the variable of a key of `[server.auth]`, never a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum App {
    /// An access key, by its number.
    Key(i64),
    /// A key of `[server.auth]`, by the name of its variable.
    File(String),
}

/// The access keys that are on, by hash, and when each use was last noted.
#[derive(Clone)]
pub(crate) struct AccessKeys(Arc<Shared>);

struct Shared {
    store: Arc<Store>,
    on: ArcSwap<Vec<KeyHash>>,
    noted: Mutex<HashMap<i64, u64>>,
}

impl AccessKeys {
    /// The keys of `store` that are on.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] when the store cannot be read.
    pub(crate) fn load(store: Arc<Store>) -> Result<Self, StoreError> {
        let on = store.access_key_hashes()?;
        Ok(Self(Arc::new(Shared {
            store,
            on: ArcSwap::from_pointee(on),
            noted: Mutex::new(HashMap::new()),
        })))
    }

    /// Reads the keys that are on again, after a change. Call it on a
    /// blocking thread.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] when the store cannot be read; the keys held
    /// before stay.
    pub(crate) fn refresh(&self) -> Result<(), StoreError> {
        let on = self.0.store.access_key_hashes()?;
        self.0.on.store(Arc::new(on));
        Ok(())
    }

    /// How many keys are on.
    pub(crate) fn count(&self) -> usize {
        self.0.on.load().len()
    }

    /// The number of the key that is on and is `sent`, compared with every
    /// key that is on, each time, in constant time.
    pub(crate) fn admit(&self, sent: &[u8]) -> Option<i64> {
        let hash: [u8; ACCESS_KEY_HASH_BYTES] = Sha256::digest(sent).into();
        let on = self.0.on.load();
        let mut found = Choice::from(0);
        let mut id = 0_i64;
        for kept in on.iter() {
            let equal = kept.hash.ct_eq(&hash);
            id = i64::conditional_select(&id, &kept.id, equal);
            found |= equal;
        }
        bool::from(found).then_some(id)
    }

    /// Whether the key numbered `id` is on and may call a provider's own API.
    pub(crate) fn passes(&self, id: i64) -> bool {
        let on = self.0.on.load();
        on.iter().any(|kept| kept.id == id && kept.pass_through)
    }

    /// Notes that a request used the key numbered `id` at `now`, at most
    /// once a minute per key, on a blocking thread, so that the request does
    /// not wait for it.
    pub(crate) fn used(&self, id: i64, now: u64) {
        {
            let mut noted = self.0.noted.lock().unwrap_or_else(PoisonError::into_inner);
            let last = noted.entry(id).or_insert(0);
            if now.saturating_sub(*last) < USE_NOTED_EVERY && *last != 0 {
                return;
            }
            *last = now;
        }
        let store = Arc::clone(&self.0.store);
        tokio::task::spawn_blocking(move || {
            if let Err(error) = store.access_key_used(id, now) {
                tracing::warn!("the last use of an access key could not be noted: {error}");
            }
        });
    }
}

impl fmt::Debug for AccessKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AccessKeys({} on)", self.0.on.load().len())
    }
}

/// A new access key, or `None` when the system gives no random bytes.
pub(crate) fn new_key() -> Option<String> {
    let mut bytes = [0_u8; RANDOM_BYTES];
    getrandom::fill(&mut bytes).ok()?;
    let digits: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Some(format!("{ACCESS_KEY_PREFIX}{digits}"))
}

/// The hash `key` is kept by.
pub(crate) fn hash(key: &str) -> [u8; ACCESS_KEY_HASH_BYTES] {
    Sha256::digest(key.as_bytes()).into()
}

/// The last four characters of `key`, which the page shows.
pub(crate) fn last_four(key: &str) -> String {
    let start = key.len().saturating_sub(4);
    key.get(start..).unwrap_or_default().to_owned()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    fn keys(made: &[&str]) -> (tempfile::TempDir, AccessKeys, Vec<i64>) {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("speakmux.db")).unwrap();
        let mut ids = Vec::new();
        for (number, key) in made.iter().enumerate() {
            let name = format!("app {number}");
            let change = store
                .create_access_key(speakmux_store::NewAccessKey {
                    name: &name,
                    hash: &hash(key),
                    last_four: &last_four(key),
                    now: 1,
                })
                .unwrap();
            match change {
                speakmux_store::KeyChange::Done(key) => ids.push(key.id),
                other => panic!("{other:?}"),
            }
        }
        let keys = AccessKeys::load(Arc::new(store)).unwrap();
        (folder, keys, ids)
    }

    #[test]
    fn a_new_key_has_the_prefix_and_256_random_bits() {
        let first = new_key().unwrap_or_default();
        let second = new_key().unwrap_or_default();
        assert!(first.starts_with(ACCESS_KEY_PREFIX));
        assert_eq!(first.len(), ACCESS_KEY_PREFIX.len() + 64);
        assert_ne!(first, second);
        assert_eq!(last_four("smx_abcdef"), "cdef");
    }

    #[test]
    fn a_key_is_admitted_by_its_number_and_no_other_is() {
        let (_folder, keys, ids) = keys(&["smx_first", "smx_second"]);

        assert_eq!(keys.admit(b"smx_second"), Some(ids[1]));
        assert_eq!(keys.admit(b"smx_first"), Some(ids[0]));
        assert_eq!(keys.admit(b"smx_third"), None);
        assert_eq!(keys.admit(b""), None);
        assert_eq!(keys.count(), 2);
    }

    #[test]
    fn a_key_turned_off_is_refused_after_a_refresh() {
        let (_folder, keys, ids) = keys(&["smx_first"]);
        keys.0.store.switch_access_key(ids[0], false).unwrap();

        keys.refresh().unwrap();

        assert_eq!(keys.admit(b"smx_first"), None);
        assert_eq!(keys.count(), 0);
    }

    #[test]
    fn keys_never_show_in_debug() {
        let (_folder, keys, _) = keys(&["smx_secret"]);
        assert_eq!(format!("{keys:?}"), "AccessKeys(1 on)");
    }
}
