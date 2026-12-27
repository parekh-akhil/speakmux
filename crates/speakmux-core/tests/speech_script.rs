//! Finding the language of a text from the script it is written in: letters
//! only, the script with the most letters wins when it reaches its share,
//! and nothing is found that the configuration does not name.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use speakmux_core::config::{LanguageConfig, Script};
use speakmux_core::speech::detect;

const HINDI: &str = "नमस्ते दुनिया";
const GUJARATI: &str = "નમસ્તે દુનિયા";

fn found(text: &str) -> Option<String> {
    detect(text, &LanguageConfig::default()).map(str::to_owned)
}

fn with_share(min_share_percent: u8) -> LanguageConfig {
    LanguageConfig {
        min_share_percent,
        ..LanguageConfig::default()
    }
}

/// Every script, each standing for a code that is its own name.
fn every_script() -> LanguageConfig {
    LanguageConfig {
        scripts: Script::ALL
            .iter()
            .map(|script| (*script, script.name().to_owned()))
            .collect(),
        ..LanguageConfig::default()
    }
}

#[test]
fn a_script_of_one_large_language_is_found_by_default() {
    for (text, language) in [
        ("Բարեւ ձեզ", "hy"),
        ("আপনাকে স্বাগতম", "bn"),
        (HINDI, "hi"),
        ("እንኳን ደህና መጡ", "am"),
        ("კეთილი იყოს თქვენი მობრძანება", "ka"),
        ("Καλώς ήρθατε", "el"),
        (GUJARATI, "gu"),
        ("ਜੀ ਆਇਆਂ ਨੂੰ", "pa"),
        ("欢迎光临", "zh"),
        ("환영합니다", "ko"),
        ("ברוכים הבאים", "he"),
        ("ようこそ", "ja"),
        ("ಸ್ವಾಗತ", "kn"),
        ("សូមស្វាគមន៍", "km"),
        ("ຍິນດີຕ້ອນຮັບ", "lo"),
        ("സ്വാഗതം", "ml"),
        ("ကြိုဆိုပါတယ်", "my"),
        ("ସ୍ୱାଗତ", "or"),
        ("ආයුබෝවන්", "si"),
        ("வரவேற்பு", "ta"),
        ("స్వాగతం", "te"),
        ("ยินดีต้อนรับ", "th"),
    ] {
        assert_eq!(found(text).as_deref(), Some(language), "{text}");
    }
}

/// Latin, Cyrillic and Arabic letters write many languages, so none is
/// guessed.
#[test]
fn a_script_of_many_languages_is_not_found_by_default() {
    for text in [
        "Hello world, how are you?",
        "¿Cómo estás?",
        "Добро пожаловать",
        "Ласкаво просимо",
        "مرحبا بكم",
        "خوش آمدید",
    ] {
        assert_eq!(found(text), None, "{text}");
    }
}

#[test]
fn japanese_is_not_taken_for_chinese() {
    // More Han than kana, as in much of written Japanese.
    assert_eq!(found("東京都知事選挙の投票日").as_deref(), Some("ja"));
    assert_eq!(found("東京の天気は晴れです").as_deref(), Some("ja"));
    assert_eq!(found("会議は午後三時に始まります").as_deref(), Some("ja"));
    // A Chinese text that quotes one kana stays Chinese.
    let quoting = format!("{}の", "这个日语字母的意思是什么".repeat(3));
    assert_eq!(found(&quoting).as_deref(), Some("zh"));
    // Without kana in the table, Han keeps its letters.
    let only_han = LanguageConfig {
        scripts: BTreeMap::from([(Script::Han, "zh".to_owned())]),
        ..LanguageConfig::default()
    };
    assert_eq!(detect("東京の天気は晴れです", &only_han), Some("zh"));
}

#[test]
fn a_text_without_letters_has_no_script() {
    assert_eq!(found(""), None);
    assert_eq!(found("   \n\t"), None);
    assert_eq!(found("12 34, 5.6! ?-() ।।॥"), None);
    // The digits and the danda of a script are not its letters.
    assert_eq!(found("१२३ ।"), None);
    assert_eq!(found("૧૨૩ ।"), None);
    assert_eq!(found("😀😀"), None);
}

/// The share is of the letters of the text of any script: 2 of 10 is
/// exactly 20 percent and is enough, 2 of 11 is not.
#[test]
fn english_names_in_hindi_text_at_and_around_the_share() {
    let hindi = "नम";
    assert_eq!(hindi.chars().filter(|c| c.is_alphabetic()).count(), 2);

    assert_eq!(found(&format!("{hindi} abcdefgh")).as_deref(), Some("hi"));
    assert_eq!(found(&format!("{hindi} abcdefghi")), None);
    assert_eq!(found(&format!("{hindi} abcdefg")).as_deref(), Some("hi"));
    // Digits, spaces and punctuation are not in the total.
    assert_eq!(
        found(&format!("{hindi} abcdefgh 1234567890 !?.,;")).as_deref(),
        Some("hi")
    );
}

#[test]
fn the_share_is_whole_numbers_with_no_rounding() {
    // 1 of 3 letters is 33.3 percent.
    let text = "नab";
    assert_eq!(detect(text, &with_share(33)), Some("hi"));
    assert_eq!(detect(text, &with_share(34)), None);
    // 1 of 1 reaches even 100.
    assert_eq!(detect("न", &with_share(100)), Some("hi"));
    assert_eq!(detect("नa", &with_share(100)), None);
    // A share above the range finds nothing and does not panic.
    assert_eq!(detect("न", &with_share(101)), None);
    assert_eq!(detect("न", &with_share(255)), None);
}

#[test]
fn the_script_with_the_most_letters_wins() {
    let mixed = format!("{HINDI} {GUJARATI} {GUJARATI}");
    assert_eq!(found(&mixed).as_deref(), Some("gu"));
    let mixed = format!("{HINDI} {HINDI} {GUJARATI}");
    assert_eq!(found(&mixed).as_deref(), Some("hi"));
}

/// Equal counts: the script first by name wins, whatever the order in the
/// text.
#[test]
fn equal_counts_are_settled_by_the_name_of_the_script() {
    assert_eq!(found("नક").as_deref(), Some("hi"));
    assert_eq!(found("કन").as_deref(), Some("hi"));
    assert_eq!(found("नमકલ").as_deref(), Some("hi"));
    assert_eq!(found("કલनम").as_deref(), Some("hi"));
    // One more letter of the later script wins.
    assert_eq!(found("नકલ").as_deref(), Some("gu"));

    let swapped = LanguageConfig {
        scripts: BTreeMap::from([
            (Script::Devanagari, "gu".to_owned()),
            (Script::Gujarati, "hi".to_owned()),
        ]),
        ..LanguageConfig::default()
    };
    assert_eq!(detect("કक", &swapped), Some("gu"));
}

/// Vowel signs are alphabetic and belong to the script of their letter, so
/// they count with it.
#[test]
fn vowel_signs_count_as_letters_of_their_script() {
    // "की" is a letter and a vowel sign, "कि" the same in the other order.
    let signs = "कीकि";
    assert_eq!(signs.chars().filter(|c| c.is_alphabetic()).count(), 4);
    assert_eq!(detect(signs, &with_share(100)), Some("hi"));
    // Four Devanagari letters against four Latin ones is 50 percent.
    assert_eq!(detect("कीकिabcd", &with_share(50)), Some("hi"));
    assert_eq!(detect("कीकिabcd", &with_share(51)), None);
}

/// A character of script Inherited, such as a combining mark that is
/// alphabetic, counts in the total only.
#[test]
fn a_combining_mark_of_no_script_counts_only_in_the_total() {
    let mark = '\u{0345}';
    assert!(mark.is_alphabetic());
    // 1 Devanagari letter alone is 100 percent; with five marks it is 1 of 6.
    assert_eq!(found("क").as_deref(), Some("hi"));
    let marked = format!("क{}", mark.to_string().repeat(5));
    assert_eq!(found(&marked), None);
    // A mark that is not alphabetic is not counted at all.
    let accent = '\u{0301}';
    assert!(!accent.is_alphabetic());
    let accented = format!("क{}", accent.to_string().repeat(50));
    assert_eq!(found(&accented).as_deref(), Some("hi"));
}

#[test]
fn a_script_the_configuration_does_not_name_is_not_found() {
    let only_gujarati = LanguageConfig {
        scripts: BTreeMap::from([(Script::Gujarati, "gu".to_owned())]),
        ..LanguageConfig::default()
    };
    assert_eq!(detect(HINDI, &only_gujarati), None);
    assert_eq!(detect(GUJARATI, &only_gujarati), Some("gu"));
    // The letters of a script that is not named stay in the total: Gujarati
    // is a third of these letters and enough, a sixth is not.
    let third = format!("{HINDI} {HINDI} {GUJARATI}");
    assert_eq!(detect(&third, &only_gujarati), Some("gu"));
    let sixth = format!("{HINDI} {HINDI} {HINDI} {HINDI} {HINDI} {GUJARATI}");
    assert_eq!(detect(&sixth, &only_gujarati), None);

    let none = LanguageConfig {
        scripts: BTreeMap::new(),
        ..LanguageConfig::default()
    };
    assert_eq!(detect(HINDI, &none), None);
}

#[test]
fn the_code_is_the_one_the_configuration_writes() {
    let config = LanguageConfig {
        scripts: BTreeMap::from([(Script::Devanagari, "mr-IN".to_owned())]),
        ..LanguageConfig::default()
    };
    assert_eq!(detect(HINDI, &config), Some("mr-IN"));
}

#[test]
fn detection_off_finds_nothing() {
    let off = LanguageConfig {
        detect: false,
        ..LanguageConfig::default()
    };
    assert_eq!(detect(HINDI, &off), None);
    assert_eq!(detect(GUJARATI, &off), None);
}

/// `enforce` is not the business of detection.
#[test]
fn detection_does_not_depend_on_enforce() {
    let config = LanguageConfig {
        enforce: false,
        ..LanguageConfig::default()
    };
    assert_eq!(detect(HINDI, &config), Some("hi"));
}

/// A letter of each script, found by the name of its script: a basic letter,
/// and letters of the extended blocks and of presentation forms.
#[test]
fn every_script_is_found_by_its_letters() {
    let samples = [
        (
            Script::Arabic,
            ["\u{0628}", "\u{08A0}", "\u{FB56}", "\u{1EE01}"],
        ),
        (
            Script::Bengali,
            ["\u{0995}", "\u{09F0}", "\u{09DC}", "\u{0985}"],
        ),
        (
            Script::Devanagari,
            ["\u{0915}", "\u{A8F2}", "\u{A8FE}", "\u{0972}"],
        ),
        (
            Script::Gujarati,
            ["\u{0A95}", "\u{0AF9}", "\u{0A85}", "\u{0AD0}"],
        ),
        (
            Script::Gurmukhi,
            ["\u{0A15}", "\u{0A5C}", "\u{0A05}", "\u{0A72}"],
        ),
        (
            Script::Kannada,
            ["\u{0C95}", "\u{0CDD}", "\u{0C85}", "\u{0CF3}"],
        ),
        (
            Script::Malayalam,
            ["\u{0D15}", "\u{0D54}", "\u{0D05}", "\u{0D3A}"],
        ),
        (
            Script::Odia,
            ["\u{0B15}", "\u{0B71}", "\u{0B05}", "\u{0B35}"],
        ),
        (
            Script::Tamil,
            ["\u{0B95}", "\u{0BD0}", "\u{0B85}", "\u{0BB9}"],
        ),
        (
            Script::Telugu,
            ["\u{0C15}", "\u{0C5D}", "\u{0C05}", "\u{0C3D}"],
        ),
        (
            Script::Armenian,
            ["\u{0561}", "\u{0531}", "\u{FB13}", "\u{0587}"],
        ),
        (
            Script::Cyrillic,
            ["\u{0436}", "\u{0416}", "\u{1C80}", "\u{A640}"],
        ),
        (
            Script::Ethiopic,
            ["\u{1200}", "\u{12A0}", "\u{2D80}", "\u{AB01}"],
        ),
        (
            Script::Georgian,
            ["\u{10D0}", "\u{10A0}", "\u{1C90}", "\u{2D00}"],
        ),
        (
            Script::Greek,
            ["\u{03B1}", "\u{0391}", "\u{1F00}", "\u{0370}"],
        ),
        (
            Script::Han,
            ["\u{6F22}", "\u{4E00}", "\u{3400}", "\u{20000}"],
        ),
        (
            Script::Hangul,
            ["\u{D55C}", "\u{AC00}", "\u{1100}", "\u{3131}"],
        ),
        (
            Script::Hebrew,
            ["\u{05D0}", "\u{05EA}", "\u{FB1D}", "\u{05F0}"],
        ),
        (
            Script::Kana,
            ["\u{3042}", "\u{30A2}", "\u{31F0}", "\u{FF71}"],
        ),
        (
            Script::Khmer,
            ["\u{1780}", "\u{17A2}", "\u{17B6}", "\u{17DC}"],
        ),
        (
            Script::Lao,
            ["\u{0E81}", "\u{0EDC}", "\u{0EB0}", "\u{0EC0}"],
        ),
        (
            Script::Myanmar,
            ["\u{1000}", "\u{AA60}", "\u{A9E0}", "\u{103F}"],
        ),
        (
            Script::Sinhala,
            ["\u{0D85}", "\u{0D9A}", "\u{0DCF}", "\u{0DF2}"],
        ),
        (
            Script::Thai,
            ["\u{0E01}", "\u{0E40}", "\u{0E30}", "\u{0E46}"],
        ),
    ];
    assert_eq!(samples.len(), Script::ALL.len());
    let config = every_script();
    for (script, letters) in samples {
        for letter in letters {
            let c = letter.chars().next().unwrap();
            assert!(c.is_alphabetic(), "U+{:04X}", u32::from(c));
            assert_eq!(
                detect(letter, &config),
                Some(script.name()),
                "U+{:04X} for {script}",
                u32::from(c)
            );
        }
    }
}

/// Characters of other scripts, Common characters and the neighbours of the
/// ranges are not letters of any script that can be named.
#[test]
fn letters_of_other_scripts_are_no_letters_of_these() {
    let config = every_script();
    for text in [
        "a", "Z", "é", "ꯀ", "ᬅ", "ꦲ", "ᠠ", "ཀ", "Ꭰ", "ⴰ", "ߊ", "\u{0345}",
    ] {
        assert_eq!(detect(text, &config), None, "{text}");
    }
}

#[test]
fn the_scripts_do_not_mix_in_the_count() {
    let config = every_script();
    // Two Tamil letters and one of each other named script: Tamil wins.
    assert_eq!(
        detect("\u{0B95}\u{0B95}\u{0C15}\u{0D15}", &config),
        Some("tamil")
    );
}

/// Input of any shape gives an answer and no panic: lone marks, the highest
/// code points, a long text.
#[test]
fn any_text_is_answered() {
    let config = every_script();
    for text in [
        "\u{0}",
        "\u{10FFFF}",
        "\u{FFFF}",
        "\u{D7FF}",
        "\u{E000}",
        "\u{200D}",
    ] {
        assert_eq!(detect(text, &config), None);
    }
    let long = "क".repeat(1_000_000);
    assert_eq!(detect(&long, &config), Some("devanagari"));
    let small_share = LanguageConfig {
        min_share_percent: 1,
        ..LanguageConfig::default()
    };
    let mostly_latin = format!("{}{}", "a".repeat(99), "क");
    assert_eq!(detect(&mostly_latin, &small_share), Some("hi"));
}

#[test]
fn the_same_text_gives_the_same_answer() {
    let config = LanguageConfig::default();
    let text = format!("{HINDI} hello {GUJARATI}");
    let first = detect(&text, &config);
    for _ in 0..3 {
        assert_eq!(detect(&text, &config), first);
    }
}
