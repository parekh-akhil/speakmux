//! Repository-level checks over every provider manifest.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use speakmux_core::manifest::{Manifest, parse, validate};

use crate::discover::{MANIFEST_FILE, ProviderDir, discover};
use crate::evidence::{Subject, check_evidence};
use crate::testlist::TestList;

const PROVIDERS_SRC: [&str; 3] = ["crates", "speakmux-providers", "src"];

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
/// Besides the manifest rules of [`load_valid`], each capability must have the
/// evidence its kind needs, read from `tests` and from files under `repo_root`:
///
/// - `done` and `partial` need the `cap_<section>_<key>` test, `unsupported`
///   needs the `unsupported_<section>_<key>` test, and the opposite test must
///   be absent; `planned` needs nothing.
/// - `done` and `partial` `recorded_tests` need a file in the provider's
///   `recordings/` folder, `live_test` needs a test named `live_...`, and
///   `docs_page` needs `docs/providers/<id>.md`.
///
/// Evidence that cannot be looked up because of an I/O error is a finding.
/// Findings are sorted by file path then message, so output is deterministic.
/// A bad folder never stops the others being checked.
#[must_use]
pub fn check(repo_root: &Path, tests: &TestList) -> Vec<Finding> {
    load(repo_root, Some(tests)).1
}

/// Loads every provider manifest under `repo_root`, sorted by `id`.
///
/// # Errors
///
/// Returns every [`Finding`] when any provider folder breaks a rule: a
/// missing, unreadable, non-UTF-8 or unparsable manifest, a semantic
/// violation, an id that differs from its folder name or is used twice, or a
/// missing providers directory. Test evidence is not looked at; that is
/// [`check`]'s job.
pub fn load_valid(repo_root: &Path) -> Result<Vec<Manifest>, Vec<Finding>> {
    let (manifests, findings) = load(repo_root, None);
    if findings.is_empty() {
        Ok(manifests)
    } else {
        Err(findings)
    }
}

fn load(repo_root: &Path, tests: Option<&TestList>) -> (Vec<Manifest>, Vec<Finding>) {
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
        loaded.extend(check_dir(repo_root, &dir, tests, &mut findings));
    }
    check_duplicate_ids(&loaded, &mut findings);
    findings.sort_by(|a, b| (&a.file, &a.message).cmp(&(&b.file, &b.message)));
    let mut manifests: Vec<Manifest> = loaded.into_iter().map(|l| l.manifest).collect();
    manifests.sort_by(|a, b| a.id.cmp(&b.id));
    (manifests, findings)
}

fn check_dir(
    repo_root: &Path,
    dir: &ProviderDir,
    tests: Option<&TestList>,
    findings: &mut Vec<Finding>,
) -> Option<Loaded> {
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
    if let Some(tests) = tests {
        let subject = Subject {
            repo_root,
            folder: &dir.path,
            folder_name: &dir.dir_name,
            manifest_file: &file,
            manifest: &manifest,
            tests,
        };
        check_evidence(&subject, findings);
    }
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
