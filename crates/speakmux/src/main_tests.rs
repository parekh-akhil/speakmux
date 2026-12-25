use clap::CommandFactory as _;

use super::*;

/// Every command below `command`, itself included, with the words that name
/// it. Left out are the `help` that clap adds and hidden commands, which
/// speakmux itself starts.
fn all(command: &clap::Command, words: &str, found: &mut Vec<(String, clap::Command)>) {
    found.push((words.to_owned(), command.clone()));
    for below in command.get_subcommands() {
        if below.get_name() != "help" && !below.is_hide_set() {
            all(below, &format!("{words} {}", below.get_name()), found);
        }
    }
}

#[test]
fn the_command_line_is_well_formed() {
    Cli::command().debug_assert();
}

#[test]
fn every_command_says_what_it_does_and_has_an_example() {
    let mut found = Vec::new();
    all(&Cli::command(), "speakmux", &mut found);
    assert!(found.len() > 6, "{}", found.len());
    for (words, command) in found {
        assert!(command.get_about().is_some(), "`{words}` has no help");
        let after = command
            .get_after_help()
            .map(ToString::to_string)
            .unwrap_or_default();
        assert!(after.starts_with("Example"), "`{words}` has no example");
        assert!(after.contains(&words), "the examples of `{words}`: {after}");
    }
}

#[test]
fn the_word_help_after_a_command_asks_for_its_help() {
    let read = |line: &str| {
        help::read::<Cli>(line.split_whitespace().map(Into::into).collect()).map(|_| ())
    };
    for line in [
        "speakmux help",
        "speakmux --help",
        "speakmux status help",
        "speakmux status --help",
        "speakmux help status",
        "speakmux admin help",
        "speakmux admin reset-password help",
        "speakmux admin help reset-password",
    ] {
        assert_eq!(read(line), Err(ExitCode::SUCCESS), "{line}");
    }
    for line in ["speakmux admin", "speakmux statsu", "speakmux stop now"] {
        assert_eq!(read(line), Err(ExitCode::from(2)), "{line}");
    }
    assert_eq!(read("speakmux stop --force"), Ok(()));
    assert_eq!(read("speakmux"), Ok(()));
    assert_eq!(read("speakmux say --out a.wav help"), Ok(()));
}
