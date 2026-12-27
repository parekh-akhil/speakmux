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
    /// Arabic, which writes Arabic, Persian, Urdu and others.
    Arabic,
    /// Armenian.
    Armenian,
    /// Bengali.
    Bengali,
    /// Cyrillic, which writes Russian, Ukrainian, Bulgarian and others.
    Cyrillic,
    /// Devanagari, which writes Hindi, Marathi and Nepali among others.
    Devanagari,
    /// Ethiopic, which writes Amharic and Tigrinya among others.
    Ethiopic,
    /// Georgian.
    Georgian,
    /// Greek.
    Greek,
    /// Gujarati.
    Gujarati,
    /// Gurmukhi, which writes Punjabi.
    Gurmukhi,
    /// Han, the characters of Chinese, which Japanese uses too.
    Han,
    /// Hangul, which writes Korean.
    Hangul,
    /// Hebrew.
    Hebrew,
    /// Hiragana and Katakana, which write Japanese with Han.
    Kana,
    /// Kannada.
    Kannada,
    /// Khmer.
    Khmer,
    /// Lao.
    Lao,
    /// Malayalam.
    Malayalam,
    /// Myanmar, which writes Burmese among others.
    Myanmar,
    /// Odia.
    Odia,
    /// Sinhala.
    Sinhala,
    /// Tamil.
    Tamil,
    /// Telugu.
    Telugu,
    /// Thai.
    Thai,
}

impl Script {
    /// Every script, in the order of its name.
    pub const ALL: [Self; 24] = [
        Self::Arabic,
        Self::Armenian,
        Self::Bengali,
        Self::Cyrillic,
        Self::Devanagari,
        Self::Ethiopic,
        Self::Georgian,
        Self::Greek,
        Self::Gujarati,
        Self::Gurmukhi,
        Self::Han,
        Self::Hangul,
        Self::Hebrew,
        Self::Kana,
        Self::Kannada,
        Self::Khmer,
        Self::Lao,
        Self::Malayalam,
        Self::Myanmar,
        Self::Odia,
        Self::Sinhala,
        Self::Tamil,
        Self::Telugu,
        Self::Thai,
    ];

    /// The script's name in the file, in lowercase.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Arabic => "arabic",
            Self::Armenian => "armenian",
            Self::Bengali => "bengali",
            Self::Cyrillic => "cyrillic",
            Self::Devanagari => "devanagari",
            Self::Ethiopic => "ethiopic",
            Self::Georgian => "georgian",
            Self::Greek => "greek",
            Self::Gujarati => "gujarati",
            Self::Gurmukhi => "gurmukhi",
            Self::Han => "han",
            Self::Hangul => "hangul",
            Self::Hebrew => "hebrew",
            Self::Kana => "kana",
            Self::Kannada => "kannada",
            Self::Khmer => "khmer",
            Self::Lao => "lao",
            Self::Malayalam => "malayalam",
            Self::Myanmar => "myanmar",
            Self::Odia => "odia",
            Self::Sinhala => "sinhala",
            Self::Tamil => "tamil",
            Self::Telugu => "telugu",
            Self::Thai => "thai",
        }
    }

    /// The language the script stands for unless the file says otherwise.
    /// None for a script that writes several languages with many speakers
    /// each: the file has to name one.
    fn usual_language(self) -> Option<&'static str> {
        match self {
            Self::Arabic | Self::Cyrillic => None,
            Self::Armenian => Some("hy"),
            Self::Bengali => Some("bn"),
            Self::Devanagari => Some("hi"),
            Self::Ethiopic => Some("am"),
            Self::Georgian => Some("ka"),
            Self::Greek => Some("el"),
            Self::Gujarati => Some("gu"),
            Self::Gurmukhi => Some("pa"),
            Self::Han => Some("zh"),
            Self::Hangul => Some("ko"),
            Self::Hebrew => Some("he"),
            Self::Kana => Some("ja"),
            Self::Kannada => Some("kn"),
            Self::Khmer => Some("km"),
            Self::Lao => Some("lo"),
            Self::Malayalam => Some("ml"),
            Self::Myanmar => Some("my"),
            Self::Odia => Some("or"),
            Self::Sinhala => Some("si"),
            Self::Tamil => Some("ta"),
            Self::Telugu => Some("te"),
            Self::Thai => Some("th"),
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
    /// The file's `[language.scripts]` replaces the default, which is every
    /// script but Arabic and Cyrillic; written empty, no script is known.
    pub scripts: BTreeMap<Script, String>,
}

impl Default for LanguageConfig {
    fn default() -> Self {
        Self {
            detect: true,
            enforce: true,
            min_share_percent: 20,
            scripts: Script::ALL
                .into_iter()
                .filter_map(|script| Some((script, script.usual_language()?.to_owned())))
                .collect(),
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
