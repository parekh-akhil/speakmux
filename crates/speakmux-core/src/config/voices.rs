//! `[voices]`: aliases, names that stand for a voice of each target.

use std::collections::BTreeMap;

use super::{ByLanguage, TargetRef};

/// `[voices]` and `[voices.aliases.<name>]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoicesConfig {
    /// Whether a voice that names an alias is replaced by the alias's voice
    /// for the target. With `false` every voice, and a chain's
    /// `default_voice`, is passed on as written. The aliases below are
    /// checked and kept all the same. Default `true`.
    pub enabled: bool,
    /// The aliases by name. Each name follows the rule for the name of a
    /// chain (see [`is_entry_name`](super::is_entry_name)). The name is looked
    /// up as written. Default none.
    pub aliases: BTreeMap<String, VoiceAlias>,
    /// `[voices.display_names]`: the name the web page shows for an alias,
    /// by the alias's name. Each is an alias of [`aliases`](Self::aliases),
    /// and follows the rule for a `display_name`. Requests keep using the
    /// alias's own name. Default none.
    pub display_names: BTreeMap<String, String>,
}

impl Default for VoicesConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            aliases: BTreeMap::new(),
            display_names: BTreeMap::new(),
        }
    }
}

impl VoicesConfig {
    /// Every field of `[voices]` that is a value of its own, in the order of
    /// the declaration: its name as the file writes it, and its value as the
    /// file would write it. The aliases and their display names are tables
    /// of their own and are not among them.
    #[must_use]
    pub fn fields(&self) -> Vec<(&'static str, String)> {
        let Self {
            enabled,
            aliases: _,
            display_names: _,
        } = self;
        vec![("enabled", enabled.to_string())]
    }
}

/// What an alias stands for: a voice for each target it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceAlias {
    /// The targets the alias has a voice for, at least one, none twice, in
    /// the order of [`AliasTarget`]: a provider entry before its models.
    pub targets: Vec<(AliasTarget, Voices)>,
}

impl VoiceAlias {
    /// The voices of the alias for `target`: those of its `provider/model`
    /// when the alias names it, else those of its provider entry. `None`
    /// when the alias names neither, so the target has no voice for it.
    #[must_use]
    pub fn voices_for(&self, target: &TargetRef) -> Option<&Voices> {
        self.voices_of_model(target).or_else(|| {
            self.targets
                .iter()
                .find(|(at, _)| at.provider == target.provider && at.model.is_none())
                .map(|(_, voices)| voices)
        })
    }

    /// The voices of the alias for `target` when the alias names its
    /// `provider/model`; `None` otherwise, even when it names the provider
    /// entry alone.
    #[must_use]
    pub fn voices_of_model(&self, target: &TargetRef) -> Option<&Voices> {
        let is_model = |at: &AliasTarget| {
            at.provider == target.provider && at.model.as_deref() == Some(target.model.as_str())
        };
        self.targets
            .iter()
            .find(|(at, _)| is_model(at))
            .map(|(_, voices)| voices)
    }
}

/// A key of an alias: a provider entry, or one model of it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AliasTarget {
    /// The name of a provider entry of the file.
    pub provider: String,
    /// The model, as the file writes it after the first `/` (see
    /// [`TargetRef::model`]), or `None` when the key is the provider entry
    /// alone. The model is not checked against any list.
    pub model: Option<String>,
}

/// The voices an alias has for one target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voices {
    /// The voice used when the request names no language or the table has
    /// none for it. Follows the rule for a voice: 1 to 200 characters, at
    /// least one not whitespace, no control or invisible format character.
    pub default: String,
    /// The voice for each language written. Empty for a plain voice.
    pub languages: ByLanguage<String>,
}

impl Voices {
    /// The voice for `language`: that of the key equal to the whole code,
    /// else of the key equal to its first part, else [`default`](Self::default);
    /// and the default when there is no language. See [`ByLanguage::get`].
    #[must_use]
    pub fn voice(&self, language: Option<&str>) -> &str {
        language
            .and_then(|code| self.languages.get(code))
            .unwrap_or(&self.default)
    }
}
