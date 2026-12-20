//! The configuration file's versions and backups, and the secrets file.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use speakmux_core::config::{
    ConfigFiles, FilesError, KEPT_BACKUPS, SecretRef, SecretsError, SecretsFile, WithSecrets,
    last_four, version,
};

fn folder() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn files_with(text: &str) -> (tempfile::TempDir, ConfigFiles) {
    let dir = folder();
    let path = dir.path().join("config.toml");
    std::fs::write(&path, text).unwrap();
    (dir, ConfigFiles::at(path))
}

#[test]
fn the_version_is_the_hash_of_the_text() {
    assert_eq!(
        version(""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_ne!(version("a"), version("b"));
}

#[test]
fn a_save_keeps_a_backup_and_undo_goes_back_one_step_at_a_time() {
    let (_dir, files) = files_with("one\n");
    let first = files.read().unwrap();
    assert_eq!(first.version, version("one\n"));
    let second = files.save(&first.version, "two\n", None).unwrap();
    let third = files.save(&second, "three\n", None).unwrap();
    assert_eq!(files.read().unwrap().text, "three\n");
    assert_eq!(files.backup_count().unwrap(), 2);

    let backup = files.newest_backup().unwrap().unwrap();
    assert_eq!(backup.text, "two\n");
    let back = files.restore(&third, &backup).unwrap();
    assert_eq!(back, version("two\n"));
    let backup = files.newest_backup().unwrap().unwrap();
    assert_eq!(backup.text, "one\n");
    files.restore(&back, &backup).unwrap();
    assert_eq!(files.read().unwrap().text, "one\n");
    assert!(files.newest_backup().unwrap().is_none());
}

#[test]
fn a_write_against_an_older_version_is_refused_and_writes_nothing() {
    let (_dir, files) = files_with("one\n");
    let old = files.read().unwrap().version;
    std::fs::write(files.config(), "edited by hand\n").unwrap();
    let refused = files.save(&old, "from the page\n", None).unwrap_err();
    let FilesError::Changed { version: now, .. } = &refused else {
        panic!("{refused:?}");
    };
    assert_eq!(now, &version("edited by hand\n"));
    assert!(refused.to_string().ends_with(
        "has changed since the page read it; reload it from the file, then make the change again"
    ));
    assert_eq!(files.read().unwrap().text, "edited by hand\n");
    assert_eq!(files.backup_count().unwrap(), 0);
}

#[test]
fn only_the_newest_backups_are_kept() {
    let (_dir, files) = files_with("0\n");
    let mut current = files.read().unwrap().version;
    for number in 1..=KEPT_BACKUPS + 3 {
        current = files.save(&current, &format!("{number}\n"), None).unwrap();
    }
    assert_eq!(files.backup_count().unwrap(), KEPT_BACKUPS);
    let newest = files.newest_backup().unwrap().unwrap();
    assert_eq!(newest.text, format!("{}\n", KEPT_BACKUPS + 2));
}

#[test]
fn undo_with_no_backup_finds_none() {
    let (_dir, files) = files_with("one\n");
    assert!(files.newest_backup().unwrap().is_none());
    assert_eq!(files.backup_count().unwrap(), 0);
}

#[cfg(unix)]
#[test]
fn the_configuration_keeps_its_permissions_and_the_secrets_file_is_private() {
    use std::os::unix::fs::PermissionsExt as _;
    let (_dir, files) = files_with("one\n");
    std::fs::set_permissions(files.config(), std::fs::Permissions::from_mode(0o640)).unwrap();
    let mut secrets = SecretsFile::default();
    secrets.set("GROQ_2", "gsk_abcdefghijklmnop");
    let current = files.read().unwrap().version;
    files.save(&current, "two\n", Some(&secrets)).unwrap();
    let mode =
        |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(files.config()), 0o640);
    assert_eq!(mode(&files.secrets_path()), 0o600);
    let backup = files.newest_backup().unwrap().unwrap();
    assert_eq!(mode(&backup.path), 0o600);
    assert_eq!(files.secrets().unwrap(), secrets);
}

#[cfg(unix)]
#[test]
fn a_secrets_file_others_may_read_is_refused_with_the_fix() {
    use std::os::unix::fs::PermissionsExt as _;
    let (dir, files) = files_with("");
    let path = files.secrets_path();
    std::fs::write(&path, "KEY = \"sk_abcdefghijklmnop\"\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    let refused = files.secrets().unwrap_err();
    assert!(matches!(refused, SecretsError::Open { mode: 0o644, .. }));
    let shown = path.display();
    assert_eq!(
        refused.to_string(),
        format!(
            "{shown}: the secrets file may be read or changed by others than its owner (mode \
             644), so the server could not start: run `chmod 600 {shown}`"
        )
    );
    assert!(!refused.to_string().contains("sk_"));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(
        files.secrets().unwrap().get("KEY"),
        Some("sk_abcdefghijklmnop")
    );
    drop(dir);
}

#[test]
fn a_missing_secrets_file_is_empty() {
    let (_dir, files) = files_with("");
    assert_eq!(files.secrets().unwrap(), SecretsFile::default());
}

#[test]
fn a_line_that_is_not_a_key_is_refused_without_showing_it() {
    for (text, line) in [
        ("A = \"x\"\nsk_live_123\n", 2),
        ("A = \"x\"\nB = 3\n", 2),
        ("1BAD = \"x\"\n", 1),
        ("[table]\nA = \"x\"\n", 1),
    ] {
        assert_eq!(SecretsFile::parse(text), Err(line), "{text}");
    }
    let dir = folder();
    let path = dir.path().join("secrets.toml");
    std::fs::write(&path, "sk_live_123 oops\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let refused = SecretsFile::read(&path).unwrap_err();
    assert!(matches!(refused, SecretsError::Syntax { line: 1, .. }));
    assert!(!refused.to_string().contains("sk_live"));
}

#[test]
fn the_text_has_a_header_and_one_line_per_key_and_debug_shows_no_value() {
    let mut secrets = SecretsFile::default();
    secrets.set("B", " value \"two\"\n");
    secrets.set("A", "one");
    let text = secrets.text();
    assert!(text.starts_with("# Keys entered on the speakmux web page"));
    assert!(
        text.ends_with("A = \"one\"\nB = 'value \"two\"'\n")
            || text.ends_with("A = \"one\"\nB = \"value \\\"two\\\"\"\n"),
        "{text}"
    );
    assert_eq!(SecretsFile::parse(&text).unwrap(), secrets);
    assert_eq!(format!("{secrets:?}"), r#"{"A", "B"}"#);
    assert!(secrets.remove("A"));
    assert!(!secrets.remove("A"));
    assert_eq!(secrets.names().collect::<Vec<_>>(), ["B"]);
}

#[test]
fn only_a_long_key_shows_its_last_four_characters() {
    assert_eq!(last_four("gsk_abcdefgh1234"), Some("1234".to_owned()));
    assert_eq!(last_four("short-key"), None);
    let mut secrets = SecretsFile::default();
    secrets.set("K", "sk-0123456789abcd");
    assert_eq!(secrets.last_four("K").as_deref(), Some("abcd"));
    assert_eq!(secrets.last_four("NONE"), None);
}

#[test]
fn a_secret_reference_reads_the_secrets_file_and_an_env_one_the_environment() {
    let env: BTreeMap<String, String> = [("SAME".to_owned(), "from env".to_owned())].into();
    let mut secrets = SecretsFile::default();
    secrets.set("SAME", "from the file");
    let source = WithSecrets {
        env: &env,
        secrets: &secrets,
    };
    let from_env = SecretRef::parse("env:SAME").unwrap();
    let from_file = SecretRef::parse("secret:SAME").unwrap();
    assert_eq!(from_env.resolve(&source).unwrap().expose(), "from env");
    assert_eq!(
        from_file.resolve(&source).unwrap().expose(),
        "from the file"
    );
    assert!(from_file.is_set(&source));
    let missing = SecretRef::parse("secret:NONE").unwrap();
    assert!(!missing.is_set(&source));
    assert_eq!(
        missing.resolve(&source).unwrap_err().message,
        "key `NONE` is not in the secrets file"
    );
    assert!(!from_file.is_set(&env));
}
