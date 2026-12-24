//! Command line parsing.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::time::Duration;

use crate::ignore_rules::DEFAULT_PATTERNS;

#[cfg(test)]
mod tests;

pub const VERSION: &str = concat!(env!("CARGO_PKG_NAME"), " ", env!("CARGO_PKG_VERSION"));

pub const USAGE: &str = "\
Usage: ripple-watch [OPTIONS] [--] COMMAND [ARGS...]

Reruns COMMAND when a watched file changes.

Options:
  -w, --watch PATH      File or directory to watch, repeatable (default: .)
  -i, --ignore PATTERN  Extra ignore pattern in .gitignore syntax, repeatable
      --no-default-ignores
                        Also react to temporary editor files and .DS_Store
      --debounce MS     Quiet time to wait for after a change (default: 100)
      --grace MS        Time between SIGTERM and SIGKILL (default: 5000)
  -h, --help            Show this help
  -V, --version         Show the version";

/// Long options whose value may also be attached with `=`.
const VALUE_OPTIONS: [&str; 4] = ["--watch", "--ignore", "--debounce", "--grace"];
const DEFAULT_DEBOUNCE: Duration = Duration::from_millis(100);
const DEFAULT_GRACE: Duration = Duration::from_secs(5);
const MAX_MILLISECONDS: u64 = 10 * 60 * 1000;

#[derive(Debug, PartialEq)]
pub enum Request {
    Watch(Config),
    Help,
    Version,
}

#[derive(Debug, PartialEq)]
pub struct Config {
    pub paths: Vec<PathBuf>,
    pub default_ignores: DefaultIgnores,
    pub ignore_patterns: Vec<String>,
    pub debounce: Duration,
    pub grace: Duration,
    pub program: OsString,
    pub arguments: Vec<OsString>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DefaultIgnores {
    Enabled,
    Disabled,
}

impl Config {
    /// Later patterns win, so the user's own ones can bring a default back with `!`.
    pub fn all_ignore_patterns(&self) -> Vec<String> {
        let defaults: &[&str] = match self.default_ignores {
            DefaultIgnores::Enabled => &DEFAULT_PATTERNS,
            DefaultIgnores::Disabled => &[],
        };
        defaults.iter().map(|pattern| pattern.to_string()).chain(self.ignore_patterns.clone()).collect()
    }
}

pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Request, String> {
    let mut arguments = arguments.into_iter();
    let mut paths = Vec::new();
    let mut default_ignores = DefaultIgnores::Enabled;
    let mut ignore_patterns = Vec::new();
    let mut debounce = DEFAULT_DEBOUNCE;
    let mut grace = DEFAULT_GRACE;

    let program = loop {
        let argument = arguments.next().ok_or("no command given")?;
        let (argument, attached_value) = split_attached_value(argument);
        let mut values = attached_value.into_iter().chain(arguments.by_ref());
        match argument.to_str() {
            Some("-h" | "--help") => return Ok(Request::Help),
            Some("-V" | "--version") => return Ok(Request::Version),
            Some(option @ ("-w" | "--watch")) => {
                paths.push(PathBuf::from(value_of(option, &mut values)?));
            }
            Some(option @ ("-i" | "--ignore")) => {
                ignore_patterns.push(text_value_of(option, &mut values)?);
            }
            Some(option @ "--debounce") => debounce = duration_of(option, &mut values)?,
            Some(option @ "--grace") => grace = duration_of(option, &mut values)?,
            Some("--no-default-ignores") => default_ignores = DefaultIgnores::Disabled,
            Some("--") => break values.next().ok_or("no command given")?,
            Some(option) if option.starts_with('-') => {
                return Err(format!("unknown option {option:?}"));
            }
            _ => break argument,
        }
    };

    if program.is_empty() {
        return Err("the command is empty".into());
    }
    if paths.is_empty() {
        paths.push(PathBuf::from("."));
    }
    Ok(Request::Watch(Config {
        paths,
        default_ignores,
        ignore_patterns,
        debounce,
        grace,
        program,
        arguments: arguments.collect(),
    }))
}

/// Splits `--watch=src`. Anything else stays whole, so that `--help=1` is an unknown option.
fn split_attached_value(argument: OsString) -> (OsString, Option<OsString>) {
    let bytes = argument.as_bytes();
    let Some(position) = bytes.iter().position(|byte| *byte == b'=') else {
        return (argument, None);
    };
    let (name, value) = (&bytes[..position], &bytes[position + 1..]);
    if !VALUE_OPTIONS.iter().any(|option| option.as_bytes() == name) {
        return (argument, None);
    }
    (OsStr::from_bytes(name).into(), Some(OsStr::from_bytes(value).into()))
}

fn value_of(option: &str, arguments: &mut impl Iterator<Item = OsString>) -> Result<OsString, String> {
    arguments.next().filter(|value| !value.is_empty()).ok_or_else(|| format!("{option} needs a value"))
}

fn text_value_of(option: &str, arguments: &mut impl Iterator<Item = OsString>) -> Result<String, String> {
    value_of(option, arguments)?
        .into_string()
        .map_err(|value| format!("{option}: {value:?} is not valid UTF-8"))
}

fn duration_of(option: &str, arguments: &mut impl Iterator<Item = OsString>) -> Result<Duration, String> {
    let text = text_value_of(option, arguments)?;
    text.parse()
        .ok()
        .filter(|milliseconds| *milliseconds <= MAX_MILLISECONDS)
        .map(Duration::from_millis)
        .ok_or_else(|| format!("{option}: {text:?} is not a number of milliseconds up to {MAX_MILLISECONDS}"))
}
