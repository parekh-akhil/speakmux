//! Help at every level: `help` after any command, and the right help after
//! a command that is wrong or unfinished.

use std::ffi::OsString;
use std::io::{self, Write as _};
use std::process::ExitCode;

use clap::error::ErrorKind;
use clap::{Command, CommandFactory, Parser};

/// The exit code of a command that is wrong or unfinished.
const WRONG_USE: u8 = 2;

/// Reads the command line `args`, whose first word is the program.
///
/// # Errors
///
/// The exit code of a command line that ends here: 0 after help or the
/// version was asked for, and 2 after a wrong or unfinished command, whose
/// problem is printed on standard error with the help of the level it got
/// to.
pub fn read<C: Parser + CommandFactory>(args: Vec<OsString>) -> Result<C, ExitCode> {
    let mut command = C::command();
    command.build();
    let args = asked_with_a_word(&command, args);
    C::try_parse_from(&args).map_err(|error| match error.kind() {
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
            // Nothing more can be done when standard output is closed.
            let _ = error.print();
            ExitCode::SUCCESS
        }
        ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
            let _ = error.print();
            ExitCode::from(WRONG_USE)
        }
        _ => {
            let (level, _) = level_of(&command, &args);
            let problem = error.render().to_string();
            // The usage that clap adds is part of the help below.
            let problem = problem
                .split_once("\n\nUsage:")
                .map_or(problem.as_str(), |(before, _)| before);
            let help = level.clone().render_help();
            let _ = writeln!(io::stderr().lock(), "{}\n\n{help}", problem.trim_end());
            ExitCode::from(WRONG_USE)
        }
    })
}

/// `args` with a last word `help` turned into `--help`, when all the words
/// before it name a command that has none below it: `speakmux status help`.
/// clap itself reads `help` after a command that has others below it.
/// `speakmux say help` speaks the word.
fn asked_with_a_word(command: &Command, mut args: Vec<OsString>) -> Vec<OsString> {
    let Some((last, before)) = args.split_last() else {
        return args;
    };
    let (level, words) = level_of(command, before);
    if last == "help"
        && level.get_name() != "say"
        && words > 0
        && words + 1 == before.len()
        && !level.has_subcommands()
    {
        args.pop();
        args.push("--help".into());
    }
    args
}

/// The deepest command that `args` name, and how many of their words name
/// it.
fn level_of<'a>(command: &'a Command, args: &[OsString]) -> (&'a Command, usize) {
    let mut level = command;
    let mut words = 0;
    for word in args.iter().skip(1) {
        if word.to_str().is_some_and(|word| word.starts_with('-')) {
            continue;
        }
        let Some(next) = level.find_subcommand(word) else {
            break;
        };
        level = next;
        words += 1;
    }
    (level, words)
}
