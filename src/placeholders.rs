//! Puts the changed files into the command's arguments.
//!
//! Every value becomes an argument of its own and never passes through a shell, so that a file name
//! cannot turn into code.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use crate::rule::CommandLine;

#[cfg(test)]
mod tests;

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
    let directory = file.parent().unwrap_or(file).as_os_str().as_bytes();
    let name = file.file_name().unwrap_or_default().as_bytes();
    let mut filled = Vec::new();
    let mut rest = argument.as_bytes();
    while let Some(byte) = rest.first() {
        if let Some(after) = rest.strip_prefix(PATH.as_bytes()) {
            filled.extend_from_slice(file.as_os_str().as_bytes());
            rest = after;
        } else if let Some(after) = rest.strip_prefix(DIRECTORY.as_bytes()) {
            filled.extend_from_slice(directory);
            rest = after;
        } else if let Some(after) = rest.strip_prefix(NAME.as_bytes()) {
            if filled.is_empty() && name.starts_with(b"-") {
                // Would be taken for an option otherwise.
                filled.extend_from_slice(b"./");
            }
            filled.extend_from_slice(name);
            rest = after;
        } else {
            filled.push(*byte);
            rest = &rest[1..];
        }
    }
    OsString::from_vec(filled)
}

fn contains_placeholder(argument: impl AsRef<OsStr>) -> bool {
    let bytes = argument.as_ref().as_bytes();
    [PATH, DIRECTORY, NAME]
        .iter()
        .any(|placeholder| bytes.windows(placeholder.len()).any(|window| window == placeholder.as_bytes()))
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

fn is_interpreter(word: &OsStr) -> bool {
    Path::new(word).file_name().is_some_and(|name| INTERPRETERS.iter().any(|known| name == *known))
}

/// `-c`, `-e`, or several short options at once as in `-ec`.
fn introduces_code(word: &OsStr) -> bool {
    match word.as_bytes() {
        [b'-', b'-', ..] => false,
        [b'-', .., last] => matches!(last, b'c' | b'e'),
        _ => false,
    }
}
