//! The admin password: the rules a new one must meet, and its Argon2id
//! hash.
//!
//! The rules follow NIST SP 800-63B: a length, and no list of passwords
//! everyone tries; no rule on which kinds of character it has. Paste and
//! password managers are welcome.

use argon2::password_hash::PasswordHasher;
use argon2::password_hash::phc::{Output, PasswordHash};
use argon2::{Algorithm, Argon2, Block, Params, Version};

/// The fewest characters a password may have.
pub const MIN_PASSWORD_CHARS: usize = 12;

/// The most characters a password may have, so that hashing one stays
/// cheap.
pub const MAX_PASSWORD_CHARS: usize = 256;

/// Words that, with digits or signs around them, make the passwords
/// everyone tries first.
const COMMON: &[&str] = &[
    "password",
    "passw0rd",
    "qwerty",
    "qwertyuiop",
    "asdfghjkl",
    "zxcvbnm",
    "letmein",
    "welcome",
    "admin",
    "administrator",
    "iloveyou",
    "monkey",
    "dragon",
    "football",
    "baseball",
    "sunshine",
    "princess",
    "trustno",
    "master",
    "superman",
    "batman",
    "shadow",
    "secret",
    "changeme",
    "default",
    "login",
    "abc",
    "abcdef",
    "abcdefgh",
    "test",
    "guest",
    "root",
    "hello",
];

/// Runs of characters that make up the passwords everyone tries.
const RUNS: &[&str] = &[
    "0123456789012345678901234567890123456789",
    "9876543210987654321098765432109876543210",
    "abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz",
    "qwertyuiopasdfghjklzxcvbnmqwertyuiopasdfghjklzxcvbnm",
];

/// Why `password` may not be the admin password, or `None` when it may.
#[must_use]
pub fn weakness(password: &str) -> Option<&'static str> {
    let length = password.chars().count();
    if length < MIN_PASSWORD_CHARS {
        return Some(
            "the password needs at least 12 characters; a few words with spaces work well",
        );
    }
    if length > MAX_PASSWORD_CHARS {
        return Some("the password may have at most 256 characters");
    }
    let lower = password.to_lowercase();
    let mut characters = lower.chars();
    let first = characters.next();
    if characters.all(|character| Some(character) == first) {
        return Some("the password is one character over and over; choose another");
    }
    if lower.contains("speakmux") {
        return Some("the password holds the name of the gateway; choose another");
    }
    let letters: String = lower.chars().filter(|c| c.is_alphabetic()).collect();
    let common = COMMON.iter().any(|word| is_repeated(&letters, word))
        || RUNS.iter().any(|run| run.contains(&lower));
    common.then_some("the password is one that people try first; choose another")
}

/// Whether `text` is `word` written one or more times.
fn is_repeated(text: &str, word: &str) -> bool {
    !text.is_empty()
        && text.len().is_multiple_of(word.len())
        && text == word.repeat(text.len() / word.len())
}

/// The Argon2id hash of `password` in the PHC form, with a new random salt
/// and the parameters Argon2 recommends, or `None` when the system gives no
/// random salt.
#[must_use]
pub fn hash(password: &str) -> Option<String> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .ok()
        .map(|hash| hash.to_string())
}

/// The memory Argon2 fills while it checks a password, about 19 MB once
/// used. Used again for the next check, it is not taken from the system
/// anew each time.
#[derive(Default)]
pub struct Memory(Vec<Block>);

/// Whether `password` is the one `hash` was made from, worked out in
/// `memory`. A hash that cannot be read matches nothing.
#[must_use]
pub fn verify(password: &str, hash: &str, memory: &mut Memory) -> bool {
    matches(password, hash, memory).unwrap_or(false)
}

/// [`verify`], or `None` when `hash` cannot be read. It does what
/// [`argon2::PasswordVerifier`] does, which takes no memory from outside: the
/// algorithm, the version, the parameters and the salt are those of `hash`.
fn matches(password: &str, hash: &str, memory: &mut Memory) -> Option<bool> {
    let hash = PasswordHash::new(hash).ok()?;
    let algorithm = Algorithm::try_from(hash.algorithm.as_str()).ok()?;
    let version = hash.version.map(Version::try_from).transpose().ok()?;
    let params = Params::try_from(&hash).ok()?;
    let (salt, expected) = (hash.salt?, hash.hash?);
    memory.0.resize(params.block_count(), Block::new());
    let argon2 = Argon2::new(algorithm, version.unwrap_or_default(), params);
    let mut output = vec![0; expected.len()];
    argon2
        .hash_password_into_with_memory(password.as_bytes(), &salt, &mut output, &mut memory.0)
        .ok()?;
    // Comparing two outputs takes the same time wherever they differ.
    Some(Output::new(&output).ok()? == expected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_password_of_any_characters_is_welcome() {
        for password in [
            "correct horse battery",
            "ऊँचे पहाड़ों पर बर्फ़",
            "x7$Lq!9pZ#2v",
            &"a".repeat(11).replace('a', "ab"),
        ] {
            assert_eq!(weakness(password), None, "{password}");
        }
    }

    #[test]
    fn a_short_long_repeated_or_common_password_is_refused() {
        for password in [
            "short",
            "elevenchars",
            &"a".repeat(MAX_PASSWORD_CHARS + 1),
            "aaaaaaaaaaaa",
            "my speakmux gateway",
            "password1234",
            "Password!2024",
            "123456789012",
            "qwertyuiopas",
            "adminadminadmin",
            "abcdefghijklmn",
            "098765432109",
        ] {
            assert!(weakness(password).is_some(), "{password}");
        }
    }

    #[test]
    fn a_hash_verifies_its_password_only() {
        let hash = hash("correct horse battery").unwrap_or_default();
        assert!(hash.starts_with("$argon2id$"), "{hash}");
        let mut memory = Memory::default();
        assert!(verify("correct horse battery", &hash, &mut memory));
        assert!(!verify("correct horse batterY", &hash, &mut memory));
        assert!(!verify("correct horse battery", "not a hash", &mut memory));
        assert!(
            verify("correct horse battery", &hash, &mut memory),
            "what an earlier check left in the memory plays no part"
        );
    }

    #[test]
    fn a_hash_is_checked_with_its_own_parameters() {
        let mut memory = Memory::default();
        for (algorithm, version, blocks, length) in [
            (Algorithm::Argon2id, Version::V0x13, 64, 32),
            (Algorithm::Argon2id, Version::V0x10, 32, 16),
            (Algorithm::Argon2i, Version::V0x13, 128, 64),
        ] {
            let params = Params::new(blocks, 3, 2, Some(length)).unwrap_or_default();
            let hash = Argon2::new(algorithm, version, params)
                .hash_password(b"correct horse battery")
                .map(|hash| hash.to_string())
                .unwrap_or_default();
            assert!(hash.contains(&format!("m={blocks},t=3,p=2")), "{hash}");
            assert!(verify("correct horse battery", &hash, &mut memory));
            assert!(!verify("correct horse batterY", &hash, &mut memory));
        }
    }
}
