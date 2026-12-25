//! `[local]`: the speech models on this computer.

use std::path::PathBuf;

use super::admin;
use super::error::Findings;
use super::raw::RawLocal;

/// The default `models_dir`.
const DEFAULT_MODELS_DIR: &str = "models";

/// `[local]`: the speech models on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalConfig {
    /// The folder of the models, as written. Default `models`. A relative path
    /// starts at the folder of the configuration file. 1 to
    /// [`MAX_PATH_LENGTH`](super::MAX_PATH_LENGTH) characters, none a control
    /// character. It is made with the first download.
    pub models_dir: PathBuf,
}

impl Default for LocalConfig {
    fn default() -> Self {
        Self {
            models_dir: PathBuf::from(DEFAULT_MODELS_DIR),
        }
    }
}

impl LocalConfig {
    /// Every field of `[local]` in the order of the declaration: its name as
    /// the file writes it, and its value as the file would write it.
    #[must_use]
    pub fn fields(&self) -> Vec<(&'static str, String)> {
        let Self { models_dir } = self;
        vec![(
            "models_dir",
            format!("{:?}", models_dir.display().to_string()),
        )]
    }
}

/// What `[local]` sets. A `models_dir` that is refused leaves the default in
/// place, and a finding says why.
pub(super) fn local(raw: &RawLocal, out: &mut Findings) -> LocalConfig {
    let folder = raw
        .models_dir
        .as_ref()
        .and_then(|raw| admin::path(raw, "models_dir", "local", out));
    folder.map_or_else(LocalConfig::default, |models_dir| LocalConfig {
        models_dir,
    })
}
