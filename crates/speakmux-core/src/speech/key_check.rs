//! What a check of a key found: whether the provider took it, and the models
//! it listed for it.

use crate::config::ChainKind;

/// What a provider listed when it accepted a key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyCheck {
    /// The models the provider listed for the key, sorted by id with none
    /// twice. `None` when the list was not read: the check had no list, or
    /// its answer could not be read.
    pub models: Option<Vec<OfferedModel>>,
}

impl KeyCheck {
    /// A check that read no list.
    #[must_use]
    pub fn without_list() -> Self {
        Self { models: None }
    }

    /// A check that read `models`, sorted by id and side, with none twice.
    #[must_use]
    pub fn with_list(mut models: Vec<OfferedModel>) -> Self {
        models.sort_by(|a, b| {
            a.id.cmp(&b.id)
                .then_with(|| side_order(a.side).cmp(&side_order(b.side)))
        });
        models.dedup_by(|later, earlier| {
            if later.id == earlier.id && later.side == earlier.side {
                earlier.voices.append(&mut later.voices);
                true
            } else {
                false
            }
        });
        for model in &mut models {
            model.voices.sort();
            model.voices.dedup();
        }
        Self {
            models: Some(models),
        }
    }
}

fn side_order(side: Option<ChainKind>) -> u8 {
    match side {
        None => 0,
        Some(ChainKind::Stt) => 1,
        Some(ChainKind::Tts) => 2,
    }
}

/// One model a provider listed for a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedModel {
    /// The model as a request names it.
    pub id: String,
    /// The side it serves, when the provider says; `None` when its list
    /// does not, as an OpenAI-compatible list does not.
    pub side: Option<ChainKind>,
    /// The voices the provider listed under it, when it lists voices as
    /// models of their own (Deepgram's `aura-2-thalia-en`); else empty.
    pub voices: Vec<String>,
}

impl OfferedModel {
    /// A model with no side and no voices.
    #[must_use]
    pub fn named(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            side: None,
            voices: Vec::new(),
        }
    }

    /// A model of `side`, with no voices.
    #[must_use]
    pub fn on(id: impl Into<String>, side: ChainKind) -> Self {
        Self {
            id: id.into(),
            side: Some(side),
            voices: Vec::new(),
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::{KeyCheck, OfferedModel};
    use crate::config::ChainKind;

    #[test]
    fn a_list_is_sorted_with_none_twice_and_voices_joined() {
        let mut first = OfferedModel::on("aura-2", ChainKind::Tts);
        first.voices = vec!["aura-2-zeus-en".into()];
        let mut second = OfferedModel::on("aura-2", ChainKind::Tts);
        second.voices = vec!["aura-2-asteria-en".into(), "aura-2-zeus-en".into()];
        let check = KeyCheck::with_list(vec![
            OfferedModel::on("nova-3", ChainKind::Stt),
            first,
            OfferedModel::on("nova-3", ChainKind::Stt),
            second,
        ]);
        let models = check.models.expect("a list");
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "aura-2");
        assert_eq!(models[0].voices, ["aura-2-asteria-en", "aura-2-zeus-en"]);
        assert_eq!(models[1].id, "nova-3");
    }

    #[test]
    fn a_check_without_a_list_has_none() {
        assert_eq!(KeyCheck::without_list().models, None);
        assert_eq!(KeyCheck::default(), KeyCheck::without_list());
    }
}
