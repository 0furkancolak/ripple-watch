//! Command line parsing.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

#[cfg(test)]
mod tests;

pub const USAGE: &str = "\
Usage: ripple-watch [OPTIONS] [--] COMMAND [ARGS...]

Reruns COMMAND when a watched file changes.

Options:
  -w, --watch PATH      File or directory to watch, repeatable (default: .)
  -i, --ignore PATTERN  Extra ignore pattern in .gitignore syntax, repeatable
      --debounce MS     Quiet time to wait for after a change (default: 100)
      --grace MS        Time between SIGTERM and SIGKILL (default: 5000)
  -h, --help            Show this help
  -V, --version         Show the version";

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
    pub ignore_patterns: Vec<String>,
    pub debounce: Duration,
    pub grace: Duration,
    pub program: OsString,
    pub arguments: Vec<OsString>,
}

pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Request, String> {
    let mut arguments = arguments.into_iter();
    let mut paths = Vec::new();
    let mut ignore_patterns = Vec::new();
    let mut debounce = DEFAULT_DEBOUNCE;
    let mut grace = DEFAULT_GRACE;

    let program = loop {
        let argument = arguments.next().ok_or("no command given")?;
        match argument.to_str() {
            Some("-h" | "--help") => return Ok(Request::Help),
            Some("-V" | "--version") => return Ok(Request::Version),
            Some(option @ ("-w" | "--watch")) => {
                paths.push(PathBuf::from(value_of(option, &mut arguments)?));
            }
            Some(option @ ("-i" | "--ignore")) => {
                ignore_patterns.push(text_value_of(option, &mut arguments)?);
            }
            Some(option @ "--debounce") => debounce = duration_of(option, &mut arguments)?,
            Some(option @ "--grace") => grace = duration_of(option, &mut arguments)?,
            Some("--") => break arguments.next().ok_or("no command given")?,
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
        ignore_patterns,
        debounce,
        grace,
        program,
        arguments: arguments.collect(),
    }))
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
