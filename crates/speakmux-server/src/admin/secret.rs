//! Random identifiers and their hashes: session identifiers and setup codes.
//! Each is kept only as its hash, compared in constant time.

use sha2::{Digest, Sha256};
use speakmux_store::SESSION_HASH_BYTES;
use subtle::ConstantTimeEq;

/// The bytes of a session identifier: 256 random bits.
const SESSION_BYTES: usize = 32;

/// The bytes of a setup code: 128 random bits.
const SETUP_BYTES: usize = 16;

/// A new session identifier as hexadecimal text, for the cookie.
pub(crate) fn session_id() -> Option<String> {
    random_hex::<SESSION_BYTES>()
}

/// A new setup code as hexadecimal text, for the setup link.
pub(crate) fn setup_code() -> Option<String> {
    random_hex::<SETUP_BYTES>()
}

/// The hash `text` is kept by.
pub(crate) fn hash(text: &str) -> [u8; SESSION_HASH_BYTES] {
    Sha256::digest(text.as_bytes()).into()
}

/// Whether `text` hashes to `kept`, compared in constant time.
pub(crate) fn matches(text: &str, kept: &[u8; SESSION_HASH_BYTES]) -> bool {
    hash(text).ct_eq(kept).into()
}

/// `N` random bytes from the operating system as lowercase hexadecimal,
/// or `None` when the system gives none.
fn random_hex<const N: usize>() -> Option<String> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).ok()?;
    Some(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Whether `text` has the shape of an identifier of `bytes` random bytes:
/// that many pairs of lowercase hexadecimal digits. Anything else is not
/// looked up.
pub(crate) fn is_hex(text: &str, bytes: usize) -> bool {
    text.len() == bytes * 2
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// The length of a session identifier in bytes.
pub(crate) const SESSION_ID_BYTES: usize = SESSION_BYTES;

/// The length of a setup code in bytes.
pub(crate) const SETUP_CODE_BYTES: usize = SETUP_BYTES;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_random_hex_of_their_length() {
        let first = session_id().unwrap_or_default();
        let second = session_id().unwrap_or_default();
        assert!(is_hex(&first, SESSION_ID_BYTES));
        assert_ne!(first, second);
        assert!(is_hex(&setup_code().unwrap_or_default(), SETUP_CODE_BYTES));
    }

    #[test]
    fn a_hash_matches_its_text_only() {
        let kept = hash("abc");
        assert!(matches("abc", &kept));
        assert!(!matches("abd", &kept));
        assert!(!is_hex("ABCD", 2));
        assert!(!is_hex("abc", 2));
    }
}
