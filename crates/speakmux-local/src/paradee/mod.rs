//! Paradee, a very small text to speech model: about 8 million weights, eight
//! voices, and English, Hindi, French and Spanish.
//!
//! sherpa-onnx has no way to run it, so it is run here, with the ONNX Runtime
//! that sherpa-onnx brings. The model reads the signs of sounds and not
//! letters. English is turned into them with the dictionaries of misaki, the
//! rest with a model of Paradee's own; neither needs eSpeak NG, which is under
//! the GPL. The steps are those of `paradee/tts.py`, version 1.3.1.

mod numbers;
mod runtime;
mod sounds;

use std::path::PathBuf;
use std::sync::{Arc, OnceLock, Weak};

use misaki_rs::fallback::{Fallback, FallbackError};
use misaki_rs::{G2P, Language};

use self::runtime::{Graph, environment, tensor};
use self::sounds::{Sounds, Tongue};
use crate::engine::{EngineError, Spoken};

/// Samples in a second of what it speaks.
const SAMPLE_RATE: u32 = 24_000;

/// The most signs it speaks at a time.
const LONGEST: usize = 510;

/// The language of each voice, in the order of their numbers.
const VOICES: [Tongue; 8] = [
    Tongue::AmericanEnglish,
    Tongue::BritishEnglish,
    Tongue::AmericanEnglish,
    Tongue::BritishEnglish,
    Tongue::Hindi,
    Tongue::Hindi,
    Tongue::French,
    Tongue::Spanish,
];

/// The number of each sign of a sound, which are those of Kokoro.
#[rustfmt::skip]
const SIGNS: [(char, i64); 114] = [
    (';', 1), (':', 2), (',', 3), ('.', 4), ('!', 5), ('?', 6), ('—', 9), ('…', 10), ('"', 11),
    ('(', 12), (')', 13), ('“', 14), ('”', 15), (' ', 16), ('\u{303}', 17), ('ʣ', 18), ('ʥ', 19),
    ('ʦ', 20), ('ʨ', 21), ('ᵝ', 22), ('ꭧ', 23), ('A', 24), ('I', 25), ('O', 31), ('Q', 33),
    ('S', 35), ('T', 36), ('W', 39), ('Y', 41), ('ᵊ', 42), ('a', 43), ('b', 44), ('c', 45),
    ('d', 46), ('e', 47), ('f', 48), ('h', 50), ('i', 51), ('j', 52), ('k', 53), ('l', 54),
    ('m', 55), ('n', 56), ('o', 57), ('p', 58), ('q', 59), ('r', 60), ('s', 61), ('t', 62),
    ('u', 63), ('v', 64), ('w', 65), ('x', 66), ('y', 67), ('z', 68), ('ɑ', 69), ('ɐ', 70),
    ('ɒ', 71), ('æ', 72), ('β', 75), ('ɔ', 76), ('ɕ', 77), ('ç', 78), ('ɖ', 80), ('ð', 81),
    ('ʤ', 82), ('ə', 83), ('ɚ', 85), ('ɛ', 86), ('ɜ', 87), ('ɟ', 90), ('ɡ', 92), ('ɥ', 99),
    ('ɨ', 101), ('ɪ', 102), ('ʝ', 103), ('ɯ', 110), ('ɰ', 111), ('ŋ', 112), ('ɳ', 113),
    ('ɲ', 114), ('ɴ', 115), ('ø', 116), ('ɸ', 118), ('θ', 119), ('œ', 120), ('ɹ', 123),
    ('ɾ', 125), ('ɻ', 126), ('ʁ', 128), ('ɽ', 129), ('ʂ', 130), ('ʃ', 131), ('ʈ', 132),
    ('ʧ', 133), ('ʊ', 135), ('ʋ', 136), ('ʌ', 138), ('ɣ', 139), ('ɤ', 140), ('χ', 142),
    ('ʎ', 143), ('ʒ', 147), ('ʔ', 148), ('ˈ', 156), ('ˌ', 157), ('ː', 158), ('ʰ', 162),
    ('ʲ', 164), ('↓', 169), ('→', 171), ('↗', 172), ('↘', 173), ('ᵻ', 177),
];

/// Words that end with a full stop and are followed by the rest of a sentence.
const SHORT: [&str; 14] = [
    "mr", "mrs", "ms", "dr", "prof", "st", "vs", "sr", "sra", "srta", "dra", "mme", "mlle", "डॉ",
];

/// The files of Paradee.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParadeeFiles {
    /// The model that speaks, an ONNX file.
    pub model: PathBuf,
    /// The model that turns words into the signs of sounds, an ONNX file.
    pub sounds: PathBuf,
    /// The words that model gets wrong, as JSON packed with gzip.
    pub words: PathBuf,
}

/// Paradee, open. It may be shared between threads.
pub struct Paradee {
    graph: Graph,
    sounds: Arc<Sounds>,
    /// The dictionaries of American and British English. Each is read when it
    /// is first needed.
    american: OnceLock<Arc<G2P>>,
    british: OnceLock<Arc<G2P>>,
}

impl Paradee {
    /// Opens the model of `files`, to run on `threads` threads.
    ///
    /// # Errors
    ///
    /// [`EngineError::FileMissing`], or [`EngineError::NotOpened`] when a file
    /// cannot be used.
    pub fn open(files: &ParadeeFiles, threads: u16) -> Result<Self, EngineError> {
        let environment = environment()?;
        let sounds = Sounds::open(&environment, &files.sounds, &files.words, 1)?;
        Ok(Self {
            graph: Graph::open(&environment, &files.model, threads)?,
            sounds: Arc::new(sounds),
            american: OnceLock::new(),
            british: OnceLock::new(),
        })
    }

    /// How many voices the model has. They are numbered from 0.
    #[must_use]
    pub fn voices(&self) -> u32 {
        VOICES.len() as u32
    }

    /// Speaks `text` with the voice of number `voice`, in the language of that
    /// voice, `speed` times as fast as usual.
    ///
    /// # Errors
    ///
    /// [`EngineError::NoSuchVoice`], and [`EngineError::NoSound`] for a text
    /// without a sound in it.
    pub fn speak(&self, text: &str, voice: u32, speed: f32) -> Result<Spoken, EngineError> {
        let tongue = usize::try_from(voice).ok();
        let tongue = tongue.and_then(|voice| VOICES.get(voice)).copied();
        let tongue = tongue.ok_or(EngineError::NoSuchVoice(voice))?;
        let mut samples = Vec::new();
        for sentence in sentences(text) {
            let sounds = self.sounds_of(sentence, tongue)?;
            for piece in pieces(&numbered(&sounds)) {
                samples.append(&mut self.run(piece, voice, speed)?);
            }
        }
        if samples.is_empty() {
            return Err(EngineError::NoSound);
        }
        Ok(Spoken {
            samples,
            sample_rate: SAMPLE_RATE,
        })
    }

    /// The signs of the sounds of `sentence`.
    fn sounds_of(&self, sentence: &str, tongue: Tongue) -> Result<String, EngineError> {
        let (dictionary, language) = match tongue {
            Tongue::AmericanEnglish => (&self.american, Language::EnglishUS),
            Tongue::BritishEnglish => (&self.british, Language::EnglishGB),
            _ => return self.sounds.sentence(sentence, tongue),
        };
        let dictionary = dictionary.get_or_init(|| {
            Arc::new_cyclic(|dictionary| {
                let unlisted = Unlisted {
                    sounds: Arc::clone(&self.sounds),
                    tongue,
                    dictionary: Weak::clone(dictionary),
                };
                let mut dictionary = G2P::with_fallback(language, Some(Box::new(unlisted)));
                // What nobody knows how to say is left out.
                dictionary.unk = String::new();
                dictionary
            })
        });
        let read = dictionary.g2p(sentence);
        read.map(|(sounds, _)| sounds)
            .map_err(|_| EngineError::NoResult)
    }

    /// The samples of one row of numbered signs.
    fn run(&self, signs: &[i64], voice: u32, speed: f32) -> Result<Vec<f32>, EngineError> {
        let mut ids = Vec::with_capacity(signs.len() + 2);
        ids.push(0);
        ids.extend_from_slice(signs);
        ids.push(0);
        self.graph.run(
            move || {
                Ok(ort::inputs![
                    "input_ids" => tensor([1, ids.len()], ids)?,
                    "speed" => ort::value::Tensor::from_array(([1_usize], vec![speed]))?,
                    "voice" => ort::value::Tensor::from_array(([1_usize], vec![i64::from(voice)]))?,
                ]
                .into())
            },
            "waveform",
        )
    }
}

/// Says the English words that are in no dictionary, most of them names.
struct Unlisted {
    sounds: Arc<Sounds>,
    tongue: Tongue,
    /// The dictionary that asks, which reads the digits in such a word. Each
    /// takes much memory, so there is no second one for them.
    dictionary: Weak<G2P>,
}

impl Fallback for Unlisted {
    fn phonemize(&self, word: &str) -> Result<String, FallbackError> {
        let digits = |digits: &str| {
            let read = self.dictionary.upgrade()?.g2p(digits).ok();
            read.map(|(sounds, _)| sounds)
        };
        let digits = |text: &str| digits(text).unwrap_or_default();
        let said = self.sounds.english(word, self.tongue, digits);
        // The word may be anybody's name, so it is in no error.
        said.map_err(|_| FallbackError::NoPhonemes {
            word: String::new(),
        })
    }
}

/// The numbers of `sounds`; what the model has no sign for is left out.
fn numbered(sounds: &str) -> Vec<i64> {
    let number = |sound| {
        let found = SIGNS.iter().find(|(sign, _)| *sign == sound);
        found.map(|(_, number)| *number)
    };
    sounds.chars().filter_map(number).collect()
}

/// `signs` in pieces the model can speak, parted at spaces where there are
/// any. One without a sound in it, as of marks alone, is left out.
fn pieces(signs: &[i64]) -> Vec<&[i64]> {
    /// The number of the space, which is the last of the marks.
    const SPACE: i64 = 16;
    let mut found = Vec::new();
    let mut rest = signs;
    while !rest.is_empty() {
        let end = if rest.len() <= LONGEST {
            rest.len()
        } else {
            let space = rest[..LONGEST].iter().rposition(|sign| *sign == SPACE);
            space.filter(|at| *at > 0).unwrap_or(LONGEST)
        };
        let (piece, after) = rest.split_at(end);
        if piece.iter().any(|sign| *sign > SPACE) {
            found.push(piece);
        }
        let spaces = after.iter().take_while(|sign| **sign == SPACE).count();
        rest = &after[spaces..];
    }
    found
}

/// The sentences of `text`. The model was taught with one at a time.
fn sentences(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut start = 0;
    for (at, sign) in text.char_indices() {
        let after = at + sign.len_utf8();
        let ends = match sign {
            '\n' | '।' | '॥' => true,
            '.' => text[after..].starts_with(char::is_whitespace) && !is_short(&text[start..at]),
            '!' | '?' | '…' => text[after..].starts_with(char::is_whitespace),
            _ => false,
        };
        if ends {
            found.push(text[start..after].trim());
            start = after;
        }
    }
    found.push(text[start..].trim());
    found.retain(|sentence| !sentence.is_empty());
    found
}

/// Whether `text` ends with a word that is written short, or with the first
/// letter of a name.
fn is_short(text: &str) -> bool {
    let last = text.rsplit(char::is_whitespace).next().unwrap_or(text);
    let mut letters = last.chars();
    let initial = letters.next().is_some_and(char::is_uppercase) && letters.next().is_none();
    // "I" is a word of its own.
    (initial && last != "I") || SHORT.contains(&last.to_lowercase().as_str())
}

#[cfg(test)]
#[allow(clippy::panic)]
mod tests {
    use std::path::PathBuf;

    use super::{LONGEST, Paradee, ParadeeFiles, Tongue, numbered, pieces, sentences};

    #[test]
    fn a_text_is_parted_into_its_sentences() {
        let text = "Dr. J. Rao paid 3.50. Really?  Yes!\nनमस्ते।आप कैसे हैं? So did I. Bye";

        assert_eq!(
            sentences(text),
            [
                "Dr. J. Rao paid 3.50.",
                "Really?",
                "Yes!",
                "नमस्ते।",
                "आप कैसे हैं?",
                "So did I.",
                "Bye"
            ]
        );
        assert!(sentences(" \n ").is_empty());
    }

    #[test]
    fn signs_are_numbered_and_unknown_ones_left_out() {
        assert_eq!(numbered("aé ˈ¿z"), [43, 16, 156, 68]);
    }

    #[test]
    fn a_long_row_is_parted_at_a_space_and_marks_alone_are_no_piece() {
        let mut row = vec![43; 400];
        row.push(16);
        row.extend([43; 1_000]);
        let parted: Vec<usize> = pieces(&row).iter().map(|piece| piece.len()).collect();

        assert_eq!(parted, [400, LONGEST, 490]);
        assert!(pieces(&[4, 16, 6]).is_empty());
    }

    /// What the Python code of Paradee, version 1.3.1 with misaki 0.9.4, makes
    /// of these texts.
    #[test]
    #[ignore = "needs the model"]
    fn live_a_text_becomes_the_signs_the_original_gives() {
        let models = std::env::var_os("SPEAKMUX_LOCAL_MODELS").unwrap_or_default();
        let folder = PathBuf::from(models).join("paradee-1.3");
        let files = ParadeeFiles {
            model: folder.join("model.onnx"),
            sounds: folder.join("g2p.onnx"),
            words: folder.join("g2p.json.gz"),
        };
        let paradee = Paradee::open(&files, 1).unwrap_or_else(|error| panic!("{error}"));
        for (tongue, text, sounds) in [
            (
                Tongue::AmericanEnglish,
                "Send the report to Priya Deshmukh in Ahmedabad before Friday, at 7:30.",
                "sˈɛnd ðə ɹəpˈɔɹt tə pɹˈɪjə dˈɛshmʌk ɪn ˈɑmɪdəbˌɑd bəfˈɔɹ fɹˈIdˌA, æt sˈɛvən θˈɜɹTi.",
            ),
            (
                Tongue::AmericanEnglish,
                "Kubexa9 costs $4.50, didn't it?",
                "kjˈubɛksə nˈIn kˈɔsts fˈɔɹ dˈɑləɹz ænd fˈɪfti sˈɛnts, dˈɪdᵊnt ɪt?",
            ),
            (
                Tongue::BritishEnglish,
                "I used to live in Leicester, near Worcestershire.",
                "ˌI jˈuːst tə lˈɪv ɪn lˈɛstə, nˌɪə wˈʊstəʃɪə.",
            ),
            (
                Tongue::Hindi,
                "मेरे पास १२३४५ रुपये और 2,50,000 शेयर हैं।",
                "mˌeːɾeː pˈaːs bˈaːɾəh hˈʌɟaːɾ tˈiːnsˈɔː pIntˈaːlis ɾˈʊpjˌeː ɔːɾ dˈoː pəcˈaːs ʃˈuːnjə ʃˈeːjəɾ hɛ\u{303}।",
            ),
            (
                Tongue::Hindi,
                "यह meeting कल 10:30 बजे होगी, please समय पर आइए।",
                "jˌəh mˈiːtɪŋ kˈʌl dˈʌs tˈiːs bˈʌɟeː hˈoːɡi, plˈiːs sˈʌmˌɛj pˈʌɾ ˈaːɪˌeː।",
            ),
            (
                Tongue::French,
                "« C'est l'été », dit-il, « et il fait 35 °C. »",
                "“ sɛ letˈe ”, dˈitˈil, “ e il fˈɛ tʁɑ\u{303}tsˈɛ\u{303}k °sˈe. ”",
            ),
            (
                Tongue::French,
                "J'ai 12 000 euros et 1 234 567 abonnés, soit 50 % de plus.",
                "ʒe duz mˈil øʁˈoz e œ\u{303} miljɔ\u{303} døsɑ\u{303} tʁɑ\u{303}tkatʁ mil sɛ\u{303}ksɑ\u{303} swasɑ\u{303}tsˈɛt abɔnˈe, swˌa sɛ\u{303}kˈɑ\u{303}t puʁ sˈɑ\u{303} də plˈy.",
            ),
            (
                Tongue::Spanish,
                "Hay 21000 personas y 1200500 árboles en la ciudad.",
                "ˈI βˌAntiˈun mˈil peɾsˈonas i ˈunmiʝˈon dosθjˈentos mˈil kinjˈɛntos ˈaɾβoles en la θjuðˈad.",
            ),
            (
                Tongue::Spanish,
                "Mándame un e-mail a las 10:45, gracias.",
                "mˈandame ˈun emˈIl a las ðjˈɛθ kwaɾˌɛntaiθˈinko, ɡɾˈaθjas.",
            ),
        ] {
            assert_eq!(paradee.sounds_of(text, tongue).as_deref(), Ok(sounds));
        }
    }
}
