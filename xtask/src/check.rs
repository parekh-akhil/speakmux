//! Repository-level checks over every provider manifest.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use speakmux_core::manifest::{Manifest, Section, Status, parse, validate};

use crate::discover::{MANIFEST_FILE, ProviderDir, discover};

const PROVIDERS_SRC: [&str; 3] = ["crates", "speakmux-providers", "src"];
const TESTS_FILE: &str = "tests.rs";

/// One problem found in the repository, located by file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// File the problem belongs to.
    pub file: PathBuf,
    /// Human-readable description naming the provider and the rule or capability.
    pub message: String,
}

struct Loaded {
    dir_name: String,
    file: PathBuf,
    manifest: Manifest,
}

/// Checks every provider folder under `repo_root` and returns all findings.
///
/// Findings are sorted by file path then message, so output is deterministic.
/// A bad folder never stops the others being checked.
#[must_use]
pub fn check(repo_root: &Path) -> Vec<Finding> {
    load(repo_root).1
}

/// Loads every provider manifest under `repo_root`, sorted by `id`.
///
/// # Errors
///
/// Returns every [`Finding`] when any provider folder breaks a rule: a
/// missing, unreadable, non-UTF-8 or unparsable manifest, a semantic
/// violation, an id that differs from its folder name or is used twice, a
/// `done` or `unsupported` capability without its test function, or a
/// missing providers directory.
pub fn load_valid(repo_root: &Path) -> Result<Vec<Manifest>, Vec<Finding>> {
    let (manifests, findings) = load(repo_root);
    if findings.is_empty() {
        Ok(manifests)
    } else {
        Err(findings)
    }
}

fn load(repo_root: &Path) -> (Vec<Manifest>, Vec<Finding>) {
    let providers_src = repo_root.join(PROVIDERS_SRC.iter().collect::<PathBuf>());
    let dirs = match discover(&providers_src) {
        Ok(dirs) => dirs,
        Err(error) => {
            let finding = Finding {
                file: providers_src,
                message: format!("providers directory cannot be read: {error}"),
            };
            return (Vec::new(), vec![finding]);
        }
    };
    let mut findings = Vec::new();
    let mut loaded = Vec::new();
    for dir in dirs {
        loaded.extend(check_dir(&dir, &mut findings));
    }
    check_duplicate_ids(&loaded, &mut findings);
    findings.sort_by(|a, b| (&a.file, &a.message).cmp(&(&b.file, &b.message)));
    let mut manifests: Vec<Manifest> = loaded.into_iter().map(|l| l.manifest).collect();
    manifests.sort_by(|a, b| a.id.cmp(&b.id));
    (manifests, findings)
}

fn check_dir(dir: &ProviderDir, findings: &mut Vec<Finding>) -> Option<Loaded> {
    let file = dir.path.join(MANIFEST_FILE);
    let mut report = |name: &str, message: String| {
        findings.push(Finding {
            file: file.clone(),
            message: format!("{name}: {message}"),
        });
    };
    let text = match &dir.manifest_text {
        None => {
            report(&dir.dir_name, format!("folder has no {MANIFEST_FILE}"));
            return None;
        }
        Some(Err(error)) => {
            report(&dir.dir_name, error.clone());
            return None;
        }
        Some(Ok(text)) => text,
    };
    let manifest = match parse(text) {
        Ok(manifest) => manifest,
        Err(error) => {
            report(&dir.dir_name, format!("{MANIFEST_FILE}: {error}"));
            return None;
        }
    };
    check_manifest(dir, &manifest, &mut report);
    check_tests_file(dir, &manifest, findings);
    Some(Loaded {
        dir_name: dir.dir_name.clone(),
        file: file.clone(),
        manifest,
    })
}

fn check_manifest(dir: &ProviderDir, manifest: &Manifest, report: &mut impl FnMut(&str, String)) {
    let id = manifest.id.as_str();
    if id != dir.dir_name {
        report(
            id,
            format!("id differs from its folder name {:?}", dir.dir_name),
        );
    }
    for violation in validate(manifest) {
        report(
            id,
            format!(
                "{:?} at {}: {}",
                violation.rule, violation.key, violation.message
            ),
        );
    }
}

fn check_tests_file(dir: &ProviderDir, manifest: &Manifest, findings: &mut Vec<Finding>) {
    let id = manifest.id.as_str();
    let tests_path = dir.path.join(TESTS_FILE);
    let tests = match fs::read_to_string(&tests_path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => {
            findings.push(Finding {
                file: tests_path,
                message: format!("{id}: {TESTS_FILE} cannot be read: {error}"),
            });
            return;
        }
    };
    let file = dir.path.join(MANIFEST_FILE);
    let sections = [
        ("stt", manifest.stt.as_ref()),
        ("tts", manifest.tts.as_ref()),
        ("common", Some(&manifest.common)),
    ];
    for (name, section) in sections {
        if let Some(section) = section {
            check_tests(id, name, section, &tests, &file, findings);
        }
    }
}

fn check_tests(
    id: &str,
    section_name: &str,
    section: &Section,
    tests: &str,
    file: &Path,
    findings: &mut Vec<Finding>,
) {
    for (key, capability) in &section.capabilities {
        let (status, prefix) = match capability.status {
            Status::Done => ("done", "cap"),
            Status::Unsupported => ("unsupported", "unsupported"),
            Status::Partial | Status::Planned => continue,
        };
        let function = format!("{prefix}_{section_name}_{key}");
        if !tests.contains(&format!("fn {function}(")) {
            findings.push(Finding {
                file: file.to_path_buf(),
                message: format!(
                    "{id}: {section_name}.{key} is {status} but {TESTS_FILE} has no `fn {function}(`"
                ),
            });
        }
    }
}

fn check_duplicate_ids(loaded: &[Loaded], findings: &mut Vec<Finding>) {
    let mut first_folder: BTreeMap<&str, &str> = BTreeMap::new();
    for entry in loaded {
        let id = entry.manifest.id.as_str();
        match first_folder.get(id) {
            Some(first) => findings.push(Finding {
                file: entry.file.clone(),
                message: format!(
                    "{id}: duplicate id, also used by folder {first:?} (this is folder {:?})",
                    entry.dir_name
                ),
            }),
            None => {
                first_folder.insert(id, entry.dir_name.as_str());
            }
        }
    }
}
