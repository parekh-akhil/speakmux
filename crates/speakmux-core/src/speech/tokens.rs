//! The tokens a provider counted for a request, for a price per token.

/// The tokens a provider reported for one request, by direction and kind:
/// what it read (`_in`) and what it wrote (`_out`), audio and text apart.
/// A kind the provider did not report counts 0.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tokens {
    /// Tokens of audio read, such as the clip of a transcription.
    pub audio_in: u64,
    /// Tokens of text read, such as the text of a synthesis.
    pub text_in: u64,
    /// Tokens of audio written, such as synthesized speech.
    pub audio_out: u64,
    /// Tokens of text written, such as a transcript.
    pub text_out: u64,
}

impl Tokens {
    /// The counts of `self` and `other` added, each kind apart; a sum too
    /// large for a `u64` stays at the largest.
    #[must_use]
    pub fn plus(self, other: Self) -> Self {
        Self {
            audio_in: self.audio_in.saturating_add(other.audio_in),
            text_in: self.text_in.saturating_add(other.text_in),
            audio_out: self.audio_out.saturating_add(other.audio_out),
            text_out: self.text_out.saturating_add(other.text_out),
        }
    }

    /// The counts of every item added, when each item has counts; `None`
    /// when there are no items or one has none, since a sum that leaves a
    /// piece out would price too little.
    #[must_use]
    pub fn total<I>(items: I) -> Option<Self>
    where
        I: IntoIterator<Item = Option<Self>>,
    {
        let mut items = items.into_iter();
        let first = items.next()??;
        items.try_fold(first, |sum, item| item.map(|tokens| sum.plus(tokens)))
    }
}

#[cfg(test)]
mod tests {
    use super::Tokens;

    const ONE: Tokens = Tokens {
        audio_in: 1,
        text_in: 2,
        audio_out: 3,
        text_out: 4,
    };

    #[test]
    fn plus_counts_each_kind_apart() {
        let sum = ONE.plus(ONE);
        assert_eq!(
            sum,
            Tokens {
                audio_in: 2,
                text_in: 4,
                audio_out: 6,
                text_out: 8,
            }
        );
    }

    #[test]
    fn plus_stays_at_the_largest() {
        let big = Tokens {
            audio_in: u64::MAX,
            ..Tokens::default()
        };
        assert_eq!(big.plus(ONE).audio_in, u64::MAX);
    }

    #[test]
    fn total_needs_every_item() {
        assert_eq!(Tokens::total([Some(ONE), Some(ONE)]), Some(ONE.plus(ONE)));
        assert_eq!(Tokens::total([Some(ONE), None]), None);
        assert_eq!(Tokens::total([None, Some(ONE)]), None);
        assert_eq!(Tokens::total(std::iter::empty()), None);
    }
}
