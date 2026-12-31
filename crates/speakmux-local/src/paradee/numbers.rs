//! Numbers in words, put together from pieces as Paradee's own code does: the
//! model learned them read this way.

use std::collections::HashMap;

/// The sounds of the pieces of numbers in one language: `0` to `99`, the
/// hundreds, and the names of the larger ones.
pub(super) type Pieces = HashMap<String, String>;

/// How a language puts a number together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Counting {
    Hindi,
    French,
    Spanish,
}

/// The sounds of `number`, after the sound or letter `before` (`#` after a
/// pause). `None` when `pieces` lacks one of them.
pub(super) fn said(
    number: u64,
    counting: Counting,
    pieces: &Pieces,
    before: char,
) -> Option<String> {
    let mut parts = Vec::new();
    match counting {
        Counting::Hindi => hindi(number, pieces, &mut parts)?,
        Counting::French => {
            french(number, pieces, &mut parts)?;
            // French stresses only the last word of a number.
            let last = parts.len().saturating_sub(1);
            for part in &mut parts[..last] {
                part.retain(|sound| !is_stress(sound));
            }
        }
        Counting::Spanish => {
            spanish(number, pieces, &mut parts)?;
            let mut before = before;
            for part in &mut parts {
                *part = softened(part, before);
                before = part.chars().last().unwrap_or(before);
            }
        }
    }
    Some(parts.join(" "))
}

fn is_stress(sound: char) -> bool {
    matches!(sound, 'ˈ' | 'ˌ')
}

/// Adds the piece `name`.
fn add(name: &str, pieces: &Pieces, to: &mut Vec<String>) -> Option<()> {
    to.push(pieces.get(name)?.clone());
    Some(())
}

/// Adds the piece of the hundreds in `number` and then that of the rest.
fn below_thousand(number: u64, pieces: &Pieces, to: &mut Vec<String>) -> Option<()> {
    if number >= 100 {
        add(&(number / 100 * 100).to_string(), pieces, to)?;
    }
    if !number.is_multiple_of(100) {
        add(&(number % 100).to_string(), pieces, to)?;
    }
    Some(())
}

fn hindi(mut number: u64, pieces: &Pieces, to: &mut Vec<String>) -> Option<()> {
    if number == 0 {
        return add("0", pieces, to);
    }
    for (size, name) in [
        (10_000_000, "crore"),
        (100_000, "lakh"),
        (1_000, "thousand"),
    ] {
        if number >= size {
            hindi(number / size, pieces, to)?;
            add(name, pieces, to)?;
            number %= size;
        }
    }
    below_thousand(number, pieces, to)
}

fn french(mut number: u64, pieces: &Pieces, to: &mut Vec<String>) -> Option<()> {
    if number == 0 {
        return add("0", pieces, to);
    }
    for (size, one, many) in [
        (1_000_000_000, "milliard", "milliards"),
        (1_000_000, "million", "millions"),
    ] {
        let count = number / size;
        if count == 1 {
            to.push("œ\u{303}".to_owned());
            add(one, pieces, to)?;
        } else if count > 1 {
            french(count, pieces, to)?;
            add(many, pieces, to)?;
        }
        number %= size;
    }
    let count = number / 1_000;
    if count > 0 {
        if count > 1 {
            french(count, pieces, to)?;
        }
        add("thousand", pieces, to)?;
    }
    below_thousand(number % 1_000, pieces, to)
}

fn spanish(number: u64, pieces: &Pieces, to: &mut Vec<String>) -> Option<()> {
    if number == 0 {
        return add("0", pieces, to);
    }
    let count = number / 1_000_000;
    if count == 1 {
        add("millón", pieces, to)?;
    } else if count > 1 {
        spanish(count, pieces, to)?;
        add("millones", pieces, to)?;
    }
    let count = number % 1_000_000 / 1_000;
    if count > 0 {
        if count > 1 {
            spanish(count, pieces, to)?;
            // "veintiuno" is "veintiún" before "mil".
            if count % 10 == 1
                && count % 100 != 11
                && let Some(last) = to.last_mut().filter(|last| last.ends_with('o'))
            {
                last.pop();
            }
        }
        add("thousand", pieces, to)?;
    }
    let rest = number % 1_000;
    if rest / 100 == 1 && rest > 100 {
        add("100+", pieces, to)?;
        return add(&(rest - 100).to_string(), pieces, to);
    }
    below_thousand(rest, pieces, to)
}

/// Spanish b, d and g are said β, ð and ɣ after a vowel and most consonants,
/// also across words.
fn softened(part: &str, before: char) -> String {
    let at = part.find(|sound| !is_stress(sound)).unwrap_or(part.len());
    let (stress, sounds) = part.split_at(at);
    let mut rest = sounds.chars();
    let soft = match rest.next() {
        Some('b') => 'β',
        Some('d') if before != 'l' => 'ð',
        Some('ɡ') => 'ɣ',
        _ => return part.to_owned(),
    };
    if matches!(before, '#' | 'n' | 'm' | 'ɲ' | 'ŋ') {
        return part.to_owned();
    }
    format!("{stress}{soft}{}", rest.as_str())
}

#[cfg(test)]
mod tests {
    use super::{Counting, Pieces, said, softened};

    /// Pieces that say their own name.
    fn pieces() -> Pieces {
        let names = (0..100).chain((1..10).map(|hundred| hundred * 100));
        let names = names.map(|name: u64| name.to_string());
        let large = [
            "crore",
            "lakh",
            "thousand",
            "milliard",
            "milliards",
            "million",
            "millions",
            "millón",
            "millones",
            "100+",
        ];
        names
            .chain(large.map(str::to_owned))
            .map(|name| (name.clone(), name))
            .collect()
    }

    #[test]
    fn a_number_is_read_as_its_language_does() {
        let read = |number, counting| said(number, counting, &pieces(), '#').unwrap_or_default();

        assert_eq!(read(0, Counting::Hindi), "0");
        assert_eq!(
            read(12_345_678, Counting::Hindi),
            "1 crore 23 lakh 45 thousand 600 78"
        );
        assert_eq!(read(1_001, Counting::French), "thousand 1");
        assert_eq!(
            read(2_001_000_200, Counting::French),
            "2 milliards œ\u{303} million 200"
        );
        assert_eq!(read(100, Counting::Spanish), "100");
        assert_eq!(
            read(1_002_101, Counting::Spanish),
            "millón 2 thousand 100+ 1"
        );
        assert_eq!(read(0, Counting::Spanish), "0");
    }

    #[test]
    fn a_missing_piece_gives_no_number() {
        assert_eq!(said(5, Counting::Hindi, &Pieces::new(), '#'), None);
    }

    #[test]
    fn spanish_sounds_soften_after_a_vowel_and_not_after_a_pause() {
        assert_eq!(softened("dˈos", 'a'), "ðˈos");
        assert_eq!(softened("ˈdos", 'l'), "ˈdos");
        assert_eq!(softened("dos", '#'), "dos");
        assert_eq!(softened("tɾes", 'a'), "tɾes");
    }
}
