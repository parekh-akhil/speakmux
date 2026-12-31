//! The models speakmux offers for this computer: what each is good for, its
//! licence, and where it comes from.
//!
//! Most come as one archive of the release pages of sherpa-onnx, Paradee as
//! single files of its makers. Each download is written here with its size and
//! SHA-256, so another file under the same name is refused.

/// Where the archives are, before the `from` of each.
pub const RELEASES: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download";

/// What a model does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Speech to text.
    Stt,
    /// Text to speech.
    Tts,
}

/// The licence of a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct License {
    /// Its short name, such as `MIT`.
    pub name: &'static str,
    /// Where its text is.
    pub url: &'static str,
    /// What it asks of whoever uses the model, in a sentence or two.
    pub about: &'static str,
}

/// A file that is downloaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Download {
    /// The path of an archive under [`RELEASES`], or the whole address of a
    /// single file.
    pub from: &'static str,
    /// Its size in bytes.
    pub bytes: u64,
    /// Its SHA-256, in hexadecimal.
    pub sha256: &'static str,
}

/// What a model comes as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A `.tar.bz2` with the files in it. It may have more, which are not
    /// kept.
    Archive(Download),
    /// Single files: one for each of the `files` of the model, in their order.
    Files(&'static [Download]),
}

impl Source {
    /// What is downloaded.
    #[must_use]
    pub fn downloads(&self) -> &[Download] {
        match self {
            Self::Archive(archive) => std::slice::from_ref(archive),
            Self::Files(files) => files,
        }
    }
}

/// A file of a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelFile {
    /// Its path in the archive; empty when it comes by itself.
    pub packed: &'static str,
    /// Its name in the folder of the model.
    pub name: &'static str,
    /// Its size in bytes.
    pub bytes: u64,
}

/// A model speakmux can fetch and run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Model {
    /// The name requests and commands use, and the name of its folder.
    pub name: &'static str,
    /// Its name for people, with who made it.
    pub title: &'static str,
    /// What it does.
    pub side: Side,
    /// What it is good for and what not, in a sentence or two.
    pub about: &'static str,
    /// The memory it takes while it is loaded, in bytes, as measured and
    /// rounded; `None` where it was not measured.
    pub memory_bytes: Option<u64>,
    /// Its licence.
    pub license: License,
    /// Where it comes from.
    pub source: Source,
    /// The files that are used.
    pub files: &'static [ModelFile],
}

impl Model {
    /// The size of its download in bytes.
    #[must_use]
    pub fn download_bytes(&self) -> u64 {
        let downloads = self.source.downloads().iter();
        downloads.map(|download| download.bytes).sum()
    }

    /// The room its files take, in bytes.
    #[must_use]
    pub fn disk_bytes(&self) -> u64 {
        self.files.iter().map(|file| file.bytes).sum()
    }
}

const MIT_WHISPER: License = License {
    name: "MIT",
    url: "https://github.com/openai/whisper/blob/main/LICENSE",
    about: "You may use it for anything, also to earn money.",
};

const APACHE_OMNILINGUAL: License = License {
    name: "Apache-2.0",
    url: "https://github.com/facebookresearch/omnilingual-asr/blob/main/LICENSE",
    about: "You may use it for anything, also to earn money.",
};

const APACHE_PARADEE: License = License {
    name: "Apache-2.0",
    url: "https://github.com/sahilmahendrakar/paradee/blob/main/LICENSE",
    about: "You may use it for anything, also to earn money.",
};

const CC_BY_PARAKEET: License = License {
    name: "CC-BY-4.0",
    url: "https://creativecommons.org/licenses/by/4.0/legalcode",
    about: "You may use it for anything, also to earn money. Whoever passes the model on must name \
            NVIDIA as its maker.",
};

const OPEN_RAIL_SUPERTONIC: License = License {
    name: "OpenRAIL-M",
    url: "https://huggingface.co/Supertone/supertonic-3/blob/main/LICENSE",
    about: "You may use it, also to earn money, but not for the purposes its text lists, such as \
            medical advice or passing as a real person. Whoever hears its speech must be told that \
            a machine made it.",
};

/// Every model, those for speech to text first and the better one of a kind
/// before the smaller one.
pub const MODELS: &[Model] = &[
    Model {
        name: "whisper-turbo",
        title: "Whisper large-v3-turbo by OpenAI",
        side: Side::Stt,
        about: "About 100 languages, with punctuation. English and Hindi were tried here and are \
                good; Gujarati is not usable.",
        memory_bytes: Some(1_800_000_000),
        license: MIT_WHISPER,
        source: Source::Archive(Download {
            from: "asr-models/sherpa-onnx-whisper-turbo.tar.bz2",
            bytes: 563_790_207,
            sha256: "b11acbbcd660b44a8e0df33724feb5aaa709cf65668f2823d59f656312544f22",
        }),
        files: &[
            ModelFile {
                packed: "sherpa-onnx-whisper-turbo/turbo-encoder.int8.onnx",
                name: "encoder.onnx",
                bytes: 674_716_297,
            },
            ModelFile {
                packed: "sherpa-onnx-whisper-turbo/turbo-decoder.int8.onnx",
                name: "decoder.onnx",
                bytes: 361_080_764,
            },
            ModelFile {
                packed: "sherpa-onnx-whisper-turbo/turbo-tokens.txt",
                name: "tokens.txt",
                bytes: 816_730,
            },
        ],
    },
    Model {
        name: "omnilingual-1b",
        title: "Omnilingual ASR 1B by Meta",
        side: Side::Stt,
        about: "More than 1,600 languages by its makers' account, many that no other model here \
                knows. Hindi and Gujarati were tried and are the best here. No punctuation, no \
                capitals, and English names are misspelt.",
        memory_bytes: Some(1_400_000_000),
        license: APACHE_OMNILINGUAL,
        source: Source::Archive(Download {
            from: "asr-models/sherpa-onnx-omnilingual-asr-1600-languages-1B-ctc-v2-int8-2026-02-05.tar.bz2",
            bytes: 787_296_506,
            sha256: "f4deae6e6cbf4ca785b89eaa3836156581208bf977ea2e6d7ae84d7efcfc3a40",
        }),
        files: &[
            ModelFile {
                packed: "sherpa-onnx-omnilingual-asr-1600-languages-1B-ctc-v2-int8-2026-02-05/model.int8.onnx",
                name: "model.onnx",
                bytes: 1_032_239_439,
            },
            ModelFile {
                packed: "sherpa-onnx-omnilingual-asr-1600-languages-1B-ctc-v2-int8-2026-02-05/tokens.txt",
                name: "tokens.txt",
                bytes: 90_630,
            },
            ModelFile {
                packed: "sherpa-onnx-omnilingual-asr-1600-languages-1B-ctc-v2-int8-2026-02-05/LICENSE",
                name: "LICENSE",
                bytes: 581,
            },
        ],
    },
    Model {
        name: "parakeet-v3",
        title: "Parakeet TDT 0.6B v3 by NVIDIA",
        side: Side::Stt,
        about: "Quick, with punctuation, in 25 languages of Europe. English was tried here and is \
                good. No Hindi, Gujarati or other language of India: it writes nonsense for them.",
        memory_bytes: Some(900_000_000),
        license: CC_BY_PARAKEET,
        source: Source::Archive(Download {
            from: "asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
            bytes: 488_140_948,
            sha256: "45894326b0394a80b928be7f80dad937e94275acd0ebbd8de356c95f4d539f9d",
        }),
        files: &[
            ModelFile {
                packed: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/encoder.int8.onnx",
                name: "encoder.onnx",
                bytes: 42_455_691,
            },
            // The encoder names this file itself, so it keeps its name.
            ModelFile {
                packed: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/encoder.int8.weights",
                name: "encoder.int8.weights",
                bytes: 610_897_920,
            },
            ModelFile {
                packed: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/decoder.int8.onnx",
                name: "decoder.onnx",
                bytes: 11_845_274,
            },
            ModelFile {
                packed: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/joiner.int8.onnx",
                name: "joiner.onnx",
                bytes: 6_355_277,
            },
            ModelFile {
                packed: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/tokens.txt",
                name: "tokens.txt",
                bytes: 93_939,
            },
            // Names the makers, which the licence asks of whoever passes it on.
            ModelFile {
                packed: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/README.md",
                name: "README.md",
                bytes: 7_693,
            },
        ],
    },
    Model {
        name: "whisper-base",
        title: "Whisper base by OpenAI",
        side: Side::Stt,
        about: "For a slow computer and English only: quick, with some slips.",
        memory_bytes: None,
        license: MIT_WHISPER,
        source: Source::Archive(Download {
            from: "asr-models/sherpa-onnx-whisper-base.tar.bz2",
            bytes: 207_557_382,
            sha256: "911b2083efd7c0dca2ac3b358b75222660dc09fb716d64fbfc417ba6c99ff3de",
        }),
        files: &[
            ModelFile {
                packed: "sherpa-onnx-whisper-base/base-encoder.int8.onnx",
                name: "encoder.onnx",
                bytes: 29_120_534,
            },
            ModelFile {
                packed: "sherpa-onnx-whisper-base/base-decoder.int8.onnx",
                name: "decoder.onnx",
                bytes: 130_672_026,
            },
            ModelFile {
                packed: "sherpa-onnx-whisper-base/base-tokens.txt",
                name: "tokens.txt",
                bytes: 816_730,
            },
        ],
    },
    Model {
        name: "omnilingual-300m",
        title: "Omnilingual ASR 300M by Meta",
        side: Side::Stt,
        about: "As omnilingual-1b, for a slow computer: good Hindi, weaker Gujarati, and English \
                with many misspellings.",
        memory_bytes: Some(800_000_000),
        license: APACHE_OMNILINGUAL,
        source: Source::Archive(Download {
            from: "asr-models/sherpa-onnx-omnilingual-asr-1600-languages-300M-ctc-v2-int8-2026-02-05.tar.bz2",
            bytes: 292_313_120,
            sha256: "951b32409aade32bd525310bb39e9666773ba3fc611a39e817f620936d76c631",
        }),
        files: &[
            ModelFile {
                packed: "sherpa-onnx-omnilingual-asr-1600-languages-300M-ctc-v2-int8-2026-02-05/model.int8.onnx",
                name: "model.onnx",
                bytes: 365_841_453,
            },
            ModelFile {
                packed: "sherpa-onnx-omnilingual-asr-1600-languages-300M-ctc-v2-int8-2026-02-05/tokens.txt",
                name: "tokens.txt",
                bytes: 90_630,
            },
            ModelFile {
                packed: "sherpa-onnx-omnilingual-asr-1600-languages-300M-ctc-v2-int8-2026-02-05/LICENSE",
                name: "LICENSE",
                bytes: 581,
            },
        ],
    },
    Model {
        name: "supertonic-3",
        title: "Supertonic 3 by Supertone",
        side: Side::Tts,
        about: "Speech in 31 languages, from Arabic to Vietnamese, in ten voices. English and Hindi \
                were tried here.",
        memory_bytes: Some(300_000_000),
        license: OPEN_RAIL_SUPERTONIC,
        source: Source::Archive(Download {
            from: "tts-models/sherpa-onnx-supertonic-3-tts-int8-2026-05-11.tar.bz2",
            bytes: 128_774_318,
            sha256: "82fa96f91c4ef8abaae3a14a3f4153facf88bed821d1f7331cec2700f432c427",
        }),
        files: &[
            ModelFile {
                packed: "sherpa-onnx-supertonic-3-tts-int8-2026-05-11/duration_predictor.int8.onnx",
                name: "duration_predictor.onnx",
                bytes: 3_700_147,
            },
            ModelFile {
                packed: "sherpa-onnx-supertonic-3-tts-int8-2026-05-11/text_encoder.int8.onnx",
                name: "text_encoder.onnx",
                bytes: 36_416_150,
            },
            ModelFile {
                packed: "sherpa-onnx-supertonic-3-tts-int8-2026-05-11/vector_estimator.int8.onnx",
                name: "vector_estimator.onnx",
                bytes: 78_400_833,
            },
            ModelFile {
                packed: "sherpa-onnx-supertonic-3-tts-int8-2026-05-11/vocoder.int8.onnx",
                name: "vocoder.onnx",
                bytes: 25_991_073,
            },
            ModelFile {
                packed: "sherpa-onnx-supertonic-3-tts-int8-2026-05-11/tts.json",
                name: "tts.json",
                bytes: 8_253,
            },
            ModelFile {
                packed: "sherpa-onnx-supertonic-3-tts-int8-2026-05-11/unicode_indexer.bin",
                name: "unicode_indexer.bin",
                bytes: 262_144,
            },
            ModelFile {
                packed: "sherpa-onnx-supertonic-3-tts-int8-2026-05-11/voice.bin",
                name: "voice.bin",
                bytes: 517_168,
            },
        ],
    },
    Model {
        name: "paradee-1.3",
        title: "Paradee 8M v1.3 by Sahil Mahendrakar",
        side: Side::Tts,
        about: "Tiny and quick speech in English, Hindi, French and Spanish, in eight voices of one \
                language each. English was tried here and is good; Hindi can be understood, with \
                some sounds blurred.",
        memory_bytes: Some(250_000_000),
        license: APACHE_PARADEE,
        source: Source::Files(&[
            Download {
                from: "https://huggingface.co/sahilmahendrakar/Paradee-8M-v1.3/resolve/b569f5efb789af5ba643a44af348427242ceb784/onnx/paradee_int8.onnx",
                bytes: 8_462_503,
                sha256: "f68ed87562d040693dd0dd34e99c11b35ca24294e2149b840503bd1f25a2199f",
            },
            Download {
                from: "https://raw.githubusercontent.com/sahilmahendrakar/paradee/2de547e45da92840a636c499eb0782e988be1e47/paradee/data/g2p.onnx",
                bytes: 919_774,
                sha256: "121609f7860de960e329b882695b46b208232af0b05f8a00918dbd91bc3c5be8",
            },
            Download {
                from: "https://raw.githubusercontent.com/sahilmahendrakar/paradee/2de547e45da92840a636c499eb0782e988be1e47/paradee/data/g2p.json.gz",
                bytes: 1_176_866,
                sha256: "021865a4b25641c47f110eec78d8f2bcab30dd8e5ebe6ca363e96624327234a5",
            },
        ]),
        files: &[
            ModelFile {
                packed: "",
                name: "model.onnx",
                bytes: 8_462_503,
            },
            ModelFile {
                packed: "",
                name: "g2p.onnx",
                bytes: 919_774,
            },
            ModelFile {
                packed: "",
                name: "g2p.json.gz",
                bytes: 1_176_866,
            },
        ],
    },
];

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn every_model_is_written_out_whole() {
        let names: BTreeSet<&str> = MODELS.iter().map(|model| model.name).collect();
        assert_eq!(names.len(), MODELS.len());
        for model in MODELS {
            let plain = |name: &str| {
                name.bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
                    && !name.starts_with('.')
            };
            assert!(plain(model.name), "{}", model.name);
            for download in model.source.downloads() {
                assert_eq!(download.sha256.len(), 64, "{}", model.name);
                assert!(download.sha256.bytes().all(|byte| byte.is_ascii_hexdigit()));
                assert!(download.bytes > 0, "{}", model.name);
            }
            match model.source {
                Source::Archive(archive) => assert!(archive.from.ends_with(".tar.bz2")),
                Source::Files(files) => {
                    assert_eq!(files.len(), model.files.len(), "{}", model.name);
                    for (download, file) in files.iter().zip(model.files) {
                        assert!(download.from.starts_with("https://"), "{}", model.name);
                        assert_eq!(download.bytes, file.bytes, "{}", model.name);
                    }
                }
            }
            assert!(model.license.url.starts_with("https://"));
            assert!(!model.files.is_empty());
            let kept: BTreeSet<&str> = model.files.iter().map(|file| file.name).collect();
            assert_eq!(kept.len(), model.files.len(), "{}", model.name);
            assert!(kept.iter().all(|name| plain(name)));
        }
    }
}
