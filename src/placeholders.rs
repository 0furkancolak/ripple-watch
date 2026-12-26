//! Puts the changed files into the command's arguments.
//!
//! Every value becomes an argument of its own and never passes through a shell, so that a file name
//! cannot turn into code.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use crate::os_text;
use crate::rule::CommandLine;

#[cfg(test)]
mod tests;
#[cfg(windows)]
mod windows;

const PATH: &str = "{path}";
const DIRECTORY: &str = "{dir}";
const NAME: &str = "{name}";

/// Programs that take code after an option such as `-c` or `-e`.
const INTERPRETERS: [&str; 12] =
    ["sh", "bash", "zsh", "dash", "ksh", "fish", "python", "python3", "perl", "ruby", "node", "osascript"];

pub fn are_used_in(command: &CommandLine) -> bool {
    command.arguments.iter().any(contains_placeholder)
}

/// Refuses placeholders where a file name would run as a program or as code.
pub fn check(command: &CommandLine) -> Result<(), String> {
    if contains_placeholder(&command.program) {
        return Err("a placeholder cannot stand for the program".into());
    }
    if code_arguments(command).any(contains_placeholder) {
        return Err("a placeholder inside of code would run file names as code, \
                    you can pass it as an argument: sh -c 'cat \"$1\"' sh {path}"
            .into());
    }
    #[cfg(windows)]
    if windows::code_arguments(command).iter().any(contains_placeholder) {
        return Err("a placeholder inside of code would run file names as code, \
                    you can give it to a program or a script file directly: findstr TODO {path}"
            .into());
    }
    Ok(())
}

/// Repeats an argument with placeholders for every file, leaving out equal results.
pub fn fill(command: &CommandLine, files: &[PathBuf]) -> CommandLine {
    let mut arguments = Vec::new();
    for argument in &command.arguments {
        if contains_placeholder(argument) {
            let values: BTreeSet<OsString> = files.iter().map(|file| fill_argument(argument, file)).collect();
            arguments.extend(values);
        } else {
            arguments.push(argument.clone());
        }
    }
    CommandLine { program: command.program.clone(), arguments }
}

fn fill_argument(argument: &OsStr, file: &Path) -> OsString {
    let mut filled = OsString::new();
    let mut rest = argument;
    while let Some((before, placeholder, after)) = split_at_placeholder(rest) {
        filled.push(before);
        match placeholder {
            PATH => filled.push(file),
            DIRECTORY => filled.push(file.parent().unwrap_or(file)),
            _ => push_name(&mut filled, file.file_name().unwrap_or_default()),
        }
        rest = after;
    }
    filled.push(rest);
    filled
}

fn push_name(filled: &mut OsString, name: &OsStr) {
    if filled.is_empty() && name.as_encoded_bytes().starts_with(b"-") {
        // Would be taken for an option otherwise.
        filled.push("./");
    }
    filled.push(name);
}

/// Returns what is before the first placeholder, the placeholder, and what is after it.
fn split_at_placeholder(text: &OsStr) -> Option<(&OsStr, &'static str, &OsStr)> {
    [PATH, DIRECTORY, NAME]
        .into_iter()
        .filter_map(|placeholder| {
            let (before, after) = os_text::split_once(text, placeholder)?;
            Some((before, placeholder, after))
        })
        .min_by_key(|(before, _, _)| before.len())
}

fn contains_placeholder(argument: impl AsRef<OsStr>) -> bool {
    split_at_placeholder(argument.as_ref()).is_some()
}

/// Also finds the shell in `env bash -c CODE`.
fn code_arguments(command: &CommandLine) -> impl Iterator<Item = &OsString> {
    let words: Vec<&OsString> = std::iter::once(&command.program).chain(&command.arguments).collect();
    let mut code = Vec::new();
    let mut takes_code = false;
    for pair in words.windows(2) {
        takes_code |= is_interpreter(pair[0]);
        if takes_code && introduces_code(pair[0]) {
            code.push(pair[1]);
        }
    }
    code.into_iter()
}

#[cfg(unix)]
fn is_interpreter(word: &OsStr) -> bool {
    Path::new(word).file_name().is_some_and(|name| INTERPRETERS.iter().any(|known| name == *known))
}

#[cfg(windows)]
fn is_interpreter(word: &OsStr) -> bool {
    INTERPRETERS.iter().any(|known| windows::is_program(word, known))
}

/// `-c`, `-e`, or several short options at once as in `-ec`.
fn introduces_code(word: &OsStr) -> bool {
    match word.as_encoded_bytes() {
        [b'-', b'-', ..] => false,
        [b'-', .., last] => matches!(last, b'c' | b'e'),
        _ => false,
    }
}
