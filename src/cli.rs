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

What to watch:
  -w, --watch PATH      File or directory to watch, repeatable (default: .)
  -i, --ignore PATTERN  Extra ignore pattern in .gitignore syntax, repeatable
      --exts LIST       Only react to files with these extensions, as in rs,toml
      --no-default-ignores
                        Also react to temporary editor files and .DS_Store
      --wait-for-removed
                        Wait for a removed directory to come back instead of exiting

When to run:
      --on-busy MODE    What a change does while the command runs (default: restart)
                          restart  stop the command and start it again
                          queue    let it finish, then run once more
                          ignore   drop the change
      --postpone        Wait for the first change before the first run
      --debounce MS     Quiet time to wait for after a change (default: 100)
      --grace MS        Time between SIGTERM and SIGKILL (default: 5000)

Other:
      --clear           Clear the terminal before every run
  -h, --help            Show this help
  -V, --version         Show the version

COMMAND finds the changed paths in RIPPLE_WATCH_CHANGED_PATHS, one per line.
RIPPLE_WATCH_TRUNCATED is set to 1 if the list is incomplete.
In a terminal, press Enter to run COMMAND again.";

/// Long options whose value may also be attached with `=`.
const VALUE_OPTIONS: [&str; 6] = ["--watch", "--ignore", "--exts", "--on-busy", "--debounce", "--grace"];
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
    /// Without the leading dot. Empty means that every file counts.
    pub extensions: Vec<String>,
    pub wait_for_removed: bool,
    pub on_busy: OnBusy,
    pub postpone: bool,
    pub debounce: Duration,
    pub grace: Duration,
    pub clear: bool,
    pub program: OsString,
    pub arguments: Vec<OsString>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DefaultIgnores {
    Enabled,
    Disabled,
}

/// What a change does while the command is still running.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OnBusy {
    Restart,
    Queue,
    Ignore,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            paths: Vec::new(),
            default_ignores: DefaultIgnores::Enabled,
            ignore_patterns: Vec::new(),
            extensions: Vec::new(),
            wait_for_removed: false,
            on_busy: OnBusy::Restart,
            postpone: false,
            debounce: DEFAULT_DEBOUNCE,
            grace: DEFAULT_GRACE,
            clear: false,
            program: OsString::new(),
            arguments: Vec::new(),
        }
    }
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

    /// Reads one option, taking its value from `values` if it has one.
    fn apply_option(
        &mut self,
        option: &str,
        values: &mut impl Iterator<Item = OsString>,
    ) -> Result<(), String> {
        match option {
            "-w" | "--watch" => self.paths.push(value_of(option, values)?.into()),
            "-i" | "--ignore" => self.ignore_patterns.push(text_value_of(option, values)?),
            "--exts" => self.extensions.extend(extensions_of(option, values)?),
            "--no-default-ignores" => self.default_ignores = DefaultIgnores::Disabled,
            "--wait-for-removed" => self.wait_for_removed = true,
            "--on-busy" => self.on_busy = on_busy_of(option, values)?,
            "--postpone" => self.postpone = true,
            "--debounce" => self.debounce = duration_of(option, values)?,
            "--grace" => self.grace = duration_of(option, values)?,
            "--clear" => self.clear = true,
            _ => return Err(format!("unknown option {option:?}")),
        }
        Ok(())
    }
}

pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Request, String> {
    let mut arguments = arguments.into_iter();
    let mut config = Config::default();

    config.program = loop {
        let argument = arguments.next().ok_or("no command given")?;
        let (argument, attached_value) = split_attached_value(argument);
        let mut values = attached_value.into_iter().chain(arguments.by_ref());
        match argument.to_str() {
            Some("-h" | "--help") => return Ok(Request::Help),
            Some("-V" | "--version") => return Ok(Request::Version),
            Some("--") => break values.next().ok_or("no command given")?,
            Some(option) if option.starts_with('-') => config.apply_option(option, &mut values)?,
            _ => break argument,
        }
    };
    config.arguments = arguments.collect();

    if config.program.is_empty() {
        return Err("the command is empty".into());
    }
    if config.paths.is_empty() {
        config.paths.push(PathBuf::from("."));
    }
    Ok(Request::Watch(config))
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

fn on_busy_of(option: &str, values: &mut impl Iterator<Item = OsString>) -> Result<OnBusy, String> {
    match text_value_of(option, values)?.as_str() {
        "restart" => Ok(OnBusy::Restart),
        "queue" => Ok(OnBusy::Queue),
        "ignore" => Ok(OnBusy::Ignore),
        other => Err(format!("{option}: {other:?} is not one of restart, queue, ignore")),
    }
}

fn extensions_of(option: &str, values: &mut impl Iterator<Item = OsString>) -> Result<Vec<String>, String> {
    let list = text_value_of(option, values)?;
    let extensions = list.split(',').map(|extension| extension.strip_prefix('.').unwrap_or(extension));
    extensions
        .map(|extension| match extension {
            // Only the part after the last dot is an extension, `tar.gz` would never match.
            "" => Err(format!("{option}: {list:?} contains an empty extension")),
            _ if extension.contains(['.', '/']) => {
                Err(format!("{option}: {extension:?} is not an extension"))
            }
            _ => Ok(extension.to_string()),
        })
        .collect()
}
