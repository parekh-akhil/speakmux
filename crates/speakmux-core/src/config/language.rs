//! `[language]` and `[language.scripts]`: finding the language of a text and
//! holding a model to the languages it lists.

use std::collections::BTreeMap;
use std::fmt;

/// A writing system that the configuration can tie to a language.
///
/// The order is the alphabetical order of the names, which is also the order
/// in which detection settles a tie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Script {
    /// Arabic.
    Arabic,
    /// Bengali.
    Bengali,
    /// Devanagari, which writes Hindi, Marathi and Nepali among others.
    Devanagari,
    /// Gujarati.
    Gujarati,
    /// Gurmukhi, which writes Punjabi.
    Gurmukhi,
    /// Kannada.
    Kannada,
    /// Malayalam.
    Malayalam,
    /// Odia.
    Odia,
    /// Tamil.
    Tamil,
    /// Telugu.
    Telugu,
}

impl Script {
    /// Every script, in the order of its name.
    pub const ALL: [Self; 10] = [
        Self::Arabic,
        Self::Bengali,
        Self::Devanagari,
        Self::Gujarati,
        Self::Gurmukhi,
        Self::Kannada,
        Self::Malayalam,
        Self::Odia,
        Self::Tamil,
        Self::Telugu,
    ];

    /// The script's name in the file, in lowercase.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Arabic => "arabic",
            Self::Bengali => "bengali",
            Self::Devanagari => "devanagari",
            Self::Gujarati => "gujarati",
            Self::Gurmukhi => "gurmukhi",
            Self::Kannada => "kannada",
            Self::Malayalam => "malayalam",
            Self::Odia => "odia",
            Self::Tamil => "tamil",
            Self::Telugu => "telugu",
        }
    }

    /// The script with this name as the file writes it, in lowercase.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|script| script.name() == name)
    }
}

impl fmt::Display for Script {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// `[language]` and `[language.scripts]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageConfig {
    /// Whether the language of a text to speak is found from its script.
    /// With `false`, the `language` of a request, `default_language` and
    /// `languages` of a chain still work. Default `true`.
    pub detect: bool,
    /// Whether a target whose model lists its languages is refused when the
    /// language of the request is known and not listed. Default `true`.
    pub enforce: bool,
    /// The least share of the letters of a text that a script needs for the
    /// text to be taken as written in it, in percent, from 1 to 100.
    /// Default 20.
    pub min_share_percent: u8,
    /// The scripts detection looks for, and the language each stands for, a
    /// code that follows the form of [`is_language_code`](super::is_language_code).
    /// The file's `[language.scripts]` replaces the default of Devanagari as
    /// `hi` and Gujarati as `gu`; written empty, no script is known.
    pub scripts: BTreeMap<Script, String>,
}

impl Default for LanguageConfig {
    fn default() -> Self {
        Self {
            detect: true,
            enforce: true,
            min_share_percent: 20,
            scripts: BTreeMap::from([
                (Script::Devanagari, "hi".to_owned()),
                (Script::Gujarati, "gu".to_owned()),
            ]),
        }
    }
}

impl LanguageConfig {
    /// Every field of `[language]` that is a value of its own, in the order
    /// of the declaration: its name as the file writes it, and its value as
    /// the file would write it. The scripts are a table of their own and are
    /// not among them.
    #[must_use]
    pub fn fields(&self) -> Vec<(&'static str, String)> {
        let Self {
            detect,
            enforce,
            min_share_percent,
            scripts: _,
        } = self;
        vec![
            ("detect", detect.to_string()),
            ("enforce", enforce.to_string()),
            ("min_share_percent", min_share_percent.to_string()),
        ]
    }
}
