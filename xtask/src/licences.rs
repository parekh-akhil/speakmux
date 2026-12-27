//! `cargo xtask licences`: writes the licence texts of everything a release
//! ships beside speakmux's own code into one file, which goes into each
//! download and the Docker image.
//!
//! Three sources: the Rust crates that are linked into the program on any
//! system of a release, with the features named, as `cargo tree` lists them; the npm
//! packages that have a module or a font in the built web page, as
//! `web/vite.config.ts` lists them; and, with `local-speech`, the texts in
//! `packaging/licences`. A text that several packages share is written once.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use thiserror::Error;

/// The list of npm packages in the page, which its build writes.
const SHIPPED: &str = "web/node_modules/.speakmux/shipped.json";

/// The folder of the texts for the speech library.
const NATIVE: &str = "packaging/licences";

/// The systems a release is built for.
const TARGETS: [&str; 5] = [
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
    "x86_64-pc-windows-msvc",
];

/// The feature that links the speech library.
const LOCAL_SPEECH: &str = "local-speech";

/// How the name of a file with a licence or a notice begins, in lowercase.
const NAMES: [&str; 6] = [
    "license",
    "licence",
    "copying",
    "copyright",
    "notice",
    "unlicense",
];

/// Why the file was not written.
#[derive(Debug, Error)]
pub enum LicencesError {
    /// Cargo could not list the crates.
    #[error("cargo {what} failed: {reason}")]
    Cargo {
        /// The command.
        what: String,
        /// What it said.
        reason: String,
    },
    /// The web page is not built.
    #[error("{SHIPPED} is not there: run `cargo xtask web` first")]
    NoPage,
    /// What Cargo or npm wrote could not be read.
    #[error("{what} could not be read: {source}")]
    Json {
        /// The file or command.
        what: String,
        /// What is wrong with it.
        source: serde_json::Error,
    },
    /// A file or folder could not be read or written.
    #[error("{path}: {source}")]
    Io {
        /// The file or folder.
        path: PathBuf,
        /// What the system says.
        source: io::Error,
    },
}

/// A package that a release ships.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Package {
    /// Its name and version.
    pub name: String,
    /// The licence it declares.
    pub licence: String,
    /// The folder of its source.
    pub folder: PathBuf,
}

/// Writes the texts of a build with `features` to `to`, and what it wrote to
/// `out`.
///
/// # Errors
///
/// See [`LicencesError`].
pub fn write(
    repo_root: &Path,
    features: &[String],
    to: &Path,
    out: &mut impl Write,
) -> Result<(), LicencesError> {
    let crates = crates(repo_root, features)?;
    let packages = npm(repo_root)?;
    let native = if features.iter().any(|feature| feature == LOCAL_SPEECH) {
        native(&repo_root.join(NATIVE))?
    } else {
        Vec::new()
    };
    let count = crates.len() + packages.len();
    let text = page(&[crates, packages].concat(), &native)?;
    fs::write(to, text).map_err(|source| at(to, source))?;
    writeln!(
        out,
        "{}: {count} packages and {} parts of the speech library",
        to.display(),
        native.len()
    )
    .map_err(|source| at(to, source))
}

/// The whole file: the texts of `packages`, each once with the packages it
/// belongs to, and then those of `native`, a name and a text each.
///
/// # Errors
///
/// [`LicencesError::Io`] when a text cannot be read.
pub fn page(packages: &[Package], native: &[(String, String)]) -> Result<String, LicencesError> {
    let mut texts: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut bare = BTreeSet::new();
    for package in packages {
        let found = texts_in(&package.folder)?;
        let label = format!("{} ({})", package.name, package.licence);
        if found.is_empty() {
            bare.insert(label.clone());
        }
        for text in found {
            texts.entry(text).or_default().insert(label.clone());
        }
    }
    let mut page = String::from(
        "speakmux is made with the software below. Each part keeps its own licence. speakmux\n\
         itself is under the Apache License 2.0, in the file LICENSE.\n",
    );
    for (text, names) in &texts {
        section(&mut page, names.iter().map(String::as_str), text);
    }
    for (name, text) in native {
        section(&mut page, [name.as_str()].into_iter(), text);
    }
    if !bare.is_empty() {
        section(
            &mut page,
            bare.iter().map(String::as_str),
            "These packages come without a file for their licence. They are used under the licence \
             named beside each, whose text is https://spdx.org/licenses/.",
        );
    }
    Ok(page)
}

/// Adds one text to `page`, below the names it belongs to.
fn section<'a>(page: &mut String, names: impl Iterator<Item = &'a str>, text: &str) {
    page.push('\n');
    page.push_str(&"=".repeat(80));
    page.push('\n');
    for name in names {
        page.push_str(name);
        page.push('\n');
    }
    page.push_str(&"-".repeat(80));
    page.push_str("\n\n");
    page.push_str(text.trim_matches('\n'));
    page.push('\n');
}

/// The text of every file with a licence or a notice in `folder` itself.
fn texts_in(folder: &Path) -> Result<Vec<String>, LicencesError> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(folder).map_err(|source| at(folder, source))? {
        let entry = entry.map_err(|source| at(folder, source))?;
        let name = entry.file_name().to_string_lossy().to_lowercase();
        let code = [".rs", ".js", ".ts", ".html"]
            .iter()
            .any(|ending| name.ends_with(ending));
        if NAMES.iter().any(|start| name.starts_with(start)) && !code && entry.path().is_file() {
            paths.push(entry.path());
        }
    }
    paths.sort();
    paths.iter().map(|path| text_of(path)).collect()
}

/// The text of the file at `path`, with line ends of one kind. A byte that is
/// not UTF-8, as in an old author's name, becomes a replacement character.
fn text_of(path: &Path) -> Result<String, LicencesError> {
    let bytes = fs::read(path).map_err(|source| at(path, source))?;
    Ok(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))
}

/// The texts of the speech library in `folder`, each with the name of its
/// file as the name of its part.
fn native(folder: &Path) -> Result<Vec<(String, String)>, LicencesError> {
    let mut texts = Vec::new();
    for entry in fs::read_dir(folder).map_err(|source| at(folder, source))? {
        let path = entry.map_err(|source| at(folder, source))?.path();
        if path.extension().is_some_and(|ending| ending == "txt") {
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            texts.push((name.into_owned(), text_of(&path)?));
        }
    }
    texts.sort();
    Ok(texts)
}

/// The crates linked into the program on the systems of a release, without speakmux's own
/// and without those that only run while it is built.
fn crates(repo_root: &Path, features: &[String]) -> Result<Vec<Package>, LicencesError> {
    let features = features.join(",");
    let mut args = vec![
        "tree",
        "--locked",
        "--package",
        "speakmux",
        "--features",
        &features,
        "--edges",
        "normal,no-proc-macro",
        "--prefix",
        "none",
        "--format",
        "{p}",
    ];
    for target in TARGETS {
        args.extend(["--target", target]);
    }
    let tree = cargo(repo_root, &args)?;
    let linked = names_in(&tree);
    let listed = cargo(
        repo_root,
        &[
            "metadata",
            "--locked",
            "--format-version",
            "1",
            "--all-features",
        ],
    )?;
    let listed: serde_json::Value =
        serde_json::from_str(&listed).map_err(|source| LicencesError::Json {
            what: "the answer of cargo metadata".to_owned(),
            source,
        })?;
    let mut crates = Vec::new();
    for package in listed["packages"].as_array().into_iter().flatten() {
        let field = |name: &str| package[name].as_str().unwrap_or_default();
        let name = format!("{} {}", field("name"), field("version"));
        // Only a crate of this repository has no source.
        if package["source"].is_null() || !linked.contains(&name) {
            continue;
        }
        let manifest = PathBuf::from(field("manifest_path"));
        crates.push(Package {
            name,
            licence: field("license").to_owned(),
            folder: manifest.parent().unwrap_or(&manifest).to_owned(),
        });
    }
    crates.sort();
    Ok(crates)
}

/// The names and versions in what `cargo tree` wrote: `serde v1.0.230`, with
/// more after it for a crate of this repository or one that was shown before.
fn names_in(tree: &str) -> BTreeSet<String> {
    tree.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let name = words.next()?;
            let version = words.next()?.strip_prefix('v')?;
            Some(format!("{name} {version}"))
        })
        .collect()
}

/// The npm packages in the built page.
fn npm(repo_root: &Path) -> Result<Vec<Package>, LicencesError> {
    let list = repo_root.join(SHIPPED);
    if !list.is_file() {
        return Err(LicencesError::NoPage);
    }
    let folders: Vec<PathBuf> = json(&list)?;
    let mut packages = Vec::new();
    for folder in folders {
        let manifest: serde_json::Value = json(&folder.join("package.json"))?;
        let field = |name: &str| manifest[name].as_str().unwrap_or_default();
        packages.push(Package {
            name: format!("{} {}", field("name"), field("version")),
            licence: field("license").to_owned(),
            folder,
        });
    }
    packages.sort();
    Ok(packages)
}

/// What the JSON file at `path` holds.
fn json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, LicencesError> {
    let bytes = fs::read(path).map_err(|source| at(path, source))?;
    serde_json::from_slice(&bytes).map_err(|source| LicencesError::Json {
        what: path.display().to_string(),
        source,
    })
}

/// What `cargo` writes when it is run with `args` in `repo_root`.
fn cargo(repo_root: &Path, args: &[&str]) -> Result<String, LicencesError> {
    let failed = |reason: String| LicencesError::Cargo {
        what: args.first().copied().unwrap_or_default().to_owned(),
        reason,
    };
    let done = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args(args)
        .current_dir(repo_root)
        .output()
        .map_err(|error| failed(error.to_string()))?;
    if !done.status.success() {
        return Err(failed(String::from_utf8_lossy(&done.stderr).into_owned()));
    }
    Ok(String::from_utf8_lossy(&done.stdout).into_owned())
}

fn at(path: &Path, source: io::Error) -> LicencesError {
    LicencesError::Io {
        path: path.to_owned(),
        source,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_of_crates_are_read_from_the_tree() {
        let tree = "speakmux v0.1.0 (/src/speakmux)\nserde v1.0.230\nserde v1.0.230 (*)\n\n";
        assert_eq!(
            names_in(tree),
            BTreeSet::from(["serde 1.0.230".to_owned(), "speakmux 0.1.0".to_owned()])
        );
    }
}
