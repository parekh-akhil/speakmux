//! How a prompt is split into key terms.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::of;

fn terms(prompt: &str) -> Vec<&str> {
    of(prompt).collect()
}

#[test]
fn a_prompt_is_split_at_commas_and_line_ends_and_each_part_trimmed() {
    assert_eq!(
        terms("Priya Deshmukh, Ahmedabad\nSurat\r\n  Vadodara "),
        ["Priya Deshmukh", "Ahmedabad", "Surat", "Vadodara"]
    );
}

#[test]
fn empty_parts_are_left_out() {
    assert_eq!(terms(",, Deshmukh ,\n\n,"), ["Deshmukh"]);
    assert!(terms("").is_empty());
    assert!(terms(" , \r\n ,").is_empty());
}

#[test]
fn a_prompt_without_a_separator_is_one_term() {
    assert_eq!(terms("Deshmukh"), ["Deshmukh"]);
    assert_eq!(terms("A short greeting."), ["A short greeting."]);
}
