//! Checks that each capability a manifest claims has the evidence its kind needs.

use std::fs;
use std::io;
use std::path::Path;

use speakmux_core::manifest::{Evidence, Manifest, SectionName, Status, evidence};

use crate::check::Finding;
use crate::testlist::TestList;

/// Where a provider's folder sits, relative to the repository root, as shown in messages.
const PROVIDERS_SRC_TEXT: &str = "crates/speakmux-providers/src";

/// Everything needed to check one provider and report what is missing.
pub(crate) struct Subject<'a> {
    pub(crate) repo_root: &'a Path,
    pub(crate) folder: &'a Path,
    pub(crate) folder_name: &'a str,
    pub(crate) manifest_file: &'a Path,
    pub(crate) manifest: &'a Manifest,
    pub(crate) tests: &'a TestList,
}

/// Appends a finding to `findings` for every capability of `subject` whose
/// evidence is missing or contradicts the manifest.
pub(crate) fn check_evidence(subject: &Subject<'_>, findings: &mut Vec<Finding>) {
    let manifest = subject.manifest;
    let sections = [
        (SectionName::Stt, "stt", manifest.stt.as_ref()),
        (SectionName::Tts, "tts", manifest.tts.as_ref()),
        (SectionName::Common, "common", Some(&manifest.common)),
    ];
    for (which, name, section) in sections {
        let Some(section) = section else { continue };
        for (key, capability) in &section.capabilities {
            let Some(kind) = evidence(which, key) else {
                continue;
            };
            let claim = Claim {
                subject,
                section: name,
                key,
                status: capability.status,
            };
            claim.check(kind, findings);
        }
    }
}

struct Claim<'a> {
    subject: &'a Subject<'a>,
    section: &'a str,
    key: &'a str,
    status: Status,
}

impl Claim<'_> {
    fn check(&self, kind: Evidence, findings: &mut Vec<Finding>) {
        match kind {
            Evidence::Test => self.check_tests(findings),
            Evidence::Recordings if self.is_claimed() => self.check_recordings(findings),
            Evidence::LiveTest if self.is_claimed() => self.check_live_test(findings),
            Evidence::Page if self.is_claimed() => self.check_page(findings),
            Evidence::Recordings | Evidence::LiveTest | Evidence::Page => {}
        }
    }

    fn is_claimed(&self) -> bool {
        matches!(self.status, Status::Done | Status::Partial)
    }

    fn report(&self, findings: &mut Vec<Finding>, message: &str) {
        findings.push(Finding {
            file: self.subject.manifest_file.to_path_buf(),
            message: format!(
                "{}: {}.{} is {}, but {message}",
                self.subject.manifest.id,
                self.section,
                self.key,
                status_word(self.status)
            ),
        });
    }

    fn check_tests(&self, findings: &mut Vec<Finding>) {
        let id = self.subject.manifest.id.as_str();
        let cap = format!("cap_{}_{}", self.section, self.key);
        let unsupported = format!("unsupported_{}_{}", self.section, self.key);
        let (needed, forbidden) = match self.status {
            Status::Done | Status::Partial => (&cap, &unsupported),
            Status::Unsupported => (&unsupported, &cap),
            Status::Planned => return,
        };
        if !self.subject.tests.has(id, needed) {
            self.report(
                findings,
                &format!("the compiled tests have no `{needed}` for it"),
            );
        }
        if self.subject.tests.has(id, forbidden) {
            self.report(
                findings,
                &format!("the compiled tests have `{forbidden}`, which says the opposite"),
            );
        }
    }

    fn check_recordings(&self, findings: &mut Vec<Finding>) {
        let folder = self.subject.folder.join("recordings");
        let shown = format!(
            "{PROVIDERS_SRC_TEXT}/{}/recordings/",
            self.subject.folder_name
        );
        match contains_file(&folder) {
            Ok(true) => {}
            Ok(false) => self.report(findings, &format!("{shown} holds no recorded file")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                self.report(findings, &format!("{shown} does not exist"));
            }
            Err(error) => self.report(findings, &format!("{shown} cannot be read: {error}")),
        }
    }

    fn check_live_test(&self, findings: &mut Vec<Finding>) {
        if !self.subject.tests.has_live(&self.subject.manifest.id) {
            self.report(findings, "the compiled tests have no test named `live_...`");
        }
    }

    fn check_page(&self, findings: &mut Vec<Finding>) {
        let id = &self.subject.manifest.id;
        let shown = format!("docs/providers/{id}.md");
        let path = self.subject.repo_root.join("docs").join("providers");
        match fs::metadata(path.join(format!("{id}.md"))) {
            Ok(metadata) if metadata.is_file() => {}
            Ok(_) => self.report(findings, &format!("{shown} is not a file")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                self.report(findings, &format!("{shown} does not exist"));
            }
            Err(error) => self.report(findings, &format!("{shown} cannot be read: {error}")),
        }
    }
}

fn status_word(status: Status) -> &'static str {
    match status {
        Status::Done => "done",
        Status::Partial => "partial",
        Status::Planned => "planned",
        Status::Unsupported => "unsupported",
    }
}

/// Whether `folder` holds a recorded file, at any depth.
///
/// An entry whose name starts with a dot is passed over, so a placeholder
/// such as `.gitkeep` is not a recording. A symbolic link is never followed
/// and never counts: a link to a file is not a recording in this folder, and
/// a link to a folder could lead back here and never end.
fn contains_file(folder: &Path) -> io::Result<bool> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        // `DirEntry::file_type` describes the entry itself, not what a link
        // points at.
        let kind = entry.file_type()?;
        if kind.is_file() || (kind.is_dir() && contains_file(&entry.path())?) {
            return Ok(true);
        }
    }
    Ok(false)
}
