//! Command line parsing.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::time::Duration;

use crate::config_file;
use crate::rule::{
    self, ChangeKind, CommandLine, DefaultIgnores, Options, Order, Placeholders, Plan, Purpose, Rule,
};
use crate::signal::Signal;

#[cfg(test)]
mod tests;

pub const VERSION: &str = concat!(env!("CARGO_PKG_NAME"), " ", env!("CARGO_PKG_VERSION"));

pub const USAGE: &str = "\
Usage: ripple-watch [OPTIONS] [--] COMMAND [ARGS...]
       ripple-watch run [--config PATH] [--summary | --list | --explain PATH] [NAME...]

Reruns COMMAND when a watched file changes. `run` takes the rules called NAME, or
all of them, from ripple-watch.toml or the file given with --config.

What to watch:
  -w, --watch PATH      File or directory to watch, repeatable (default: .)
  -i, --ignore PATTERN  Extra ignore pattern in .gitignore syntax, repeatable
      --exts LIST       Only react to files with these extensions, as in rs,toml
      --events LIST     Only react to these: create, remove, change
      --no-default-ignores
                        Also react to temporary editor files and .DS_Store
      --wait-for-removed
                        Wait for a removed directory to come back instead of exiting
      --poll MS         Look at the files this often, for network drives

When to run:
      --on-busy MODE    What a change does while the command runs (default: restart)
                          restart  stop the command and start it again
                          queue    let it finish, then run once more
                          ignore   drop the change
      --postpone        Wait for the first change before the first run
      --debounce MS     Quiet time to wait for after a change (default: 100)

How to stop COMMAND:
      --signal NAME     Signal that asks it to end (default: TERM)
      --grace MS        Time until SIGKILL follows (default: 5000)
      --timeout MS      Stop a run that takes longer
      --reload-signal NAME
                        Send this to the running COMMAND instead of restarting it

After a run:
      --on-success SCRIPT
                        Give this to `sh -c` when COMMAND ends with status 0
      --on-failure SCRIPT
                        The same for any other end, except for being restarted
      --notify          Show a desktop notification for a failure and the recovery
      --quiet           Show the output of COMMAND only if it fails

Other:
      --clear           Clear the terminal before every run
      --list            Show the watched files instead of running COMMAND
      --explain PATH    Tell why a file is watched or not
      --summary         Sum the latest runs up before leaving
      --no-placeholders Pass {path}, {dir} and {name} to COMMAND as they are
  -h, --help            Show this help
  -V, --version         Show the version

{path}, {dir} and {name} in ARGS stand for the changed files, with one argument each.
COMMAND finds the changed paths in RIPPLE_WATCH_CHANGED_PATHS, one per line.
RIPPLE_WATCH_TRUNCATED is set to 1 if the list is incomplete. SCRIPT gets the same,
and the result in RIPPLE_WATCH_EXIT_CODE and RIPPLE_WATCH_DURATION_MS.
In a terminal, press Enter to run COMMAND again or h for the other keys.";

/// Long options whose value may also be attached with `=`.
const VALUE_OPTIONS: [&str; 15] = [
    "--watch",
    "--ignore",
    "--exts",
    "--on-busy",
    "--debounce",
    "--grace",
    "--config",
    "--signal",
    "--reload-signal",
    "--timeout",
    "--on-success",
    "--on-failure",
    "--poll",
    "--events",
    "--explain",
];

/// Work with `run` as well.
const SHARED_OPTIONS: [&str; 3] = ["--summary", "--list", "--explain"];

#[derive(Debug, PartialEq)]
pub enum Request {
    /// The rules given on the command line itself.
    Watch(Plan),
    /// Rules from a file.
    Run(Selected),
    Help,
    Version,
}

#[derive(Debug, PartialEq)]
pub struct Selected {
    pub config: PathBuf,
    /// Empty means all rules.
    pub names: Vec<String>,
    pub options: Options,
}

pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Request, String> {
    let mut arguments = arguments.into_iter().peekable();
    if arguments.next_if(|argument| argument == "run").is_some() {
        return parse_run(arguments);
    }
    parse_watch(arguments)
}

fn parse_run(mut arguments: impl Iterator<Item = OsString>) -> Result<Request, String> {
    let mut selected =
        Selected { config: config_file::DEFAULT_NAME.into(), names: Vec::new(), options: Options::default() };
    while let Some(argument) = arguments.next() {
        let (argument, attached_value) = split_attached_value(argument);
        let mut values = attached_value.into_iter().chain(arguments.by_ref());
        match argument.to_str() {
            Some("-h" | "--help") => return Ok(Request::Help),
            Some("--config") => selected.config = value_of("--config", &mut values)?.into(),
            Some(option) if is_shared(option) => {
                apply_shared_option(&mut selected.options, option, &mut values)?
            }
            Some(option) if option.starts_with('-') => {
                return Err(format!(
                    "{} does not work with run, rules take their options from the file",
                    name_of(option)
                ));
            }
            Some(name) => selected.names.push(name.to_string()),
            None => return Err(format!("{argument:?} is not valid UTF-8")),
        }
    }
    Ok(Request::Run(selected))
}

fn parse_watch(mut arguments: impl Iterator<Item = OsString>) -> Result<Request, String> {
    let mut rule = Rule::default();
    let mut options = Options::default();
    rule.command.program = loop {
        let Some(argument) = arguments.next() else {
            if options.purpose == Purpose::Watch {
                return Err("no command given".into());
            }
            return Ok(Request::Watch(Plan {
                rules: vec![rule.with_default_path()],
                order: Order::default(),
                options,
            }));
        };
        let (argument, attached_value) = split_attached_value(argument);
        let mut values = attached_value.into_iter().chain(arguments.by_ref());
        match argument.to_str() {
            Some("-h" | "--help") => return Ok(Request::Help),
            Some("-V" | "--version") => return Ok(Request::Version),
            Some("--") => break values.next().ok_or("no command given")?,
            Some(option) if is_shared(option) => apply_shared_option(&mut options, option, &mut values)?,
            Some(option) if option.starts_with('-') => apply_option(&mut rule, option, &mut values)?,
            _ => break argument,
        }
    };
    rule.command.arguments = arguments.collect();
    Ok(Request::Watch(Plan { rules: vec![rule.finish()?], order: Order::default(), options }))
}

fn is_shared(option: &str) -> bool {
    SHARED_OPTIONS.contains(&option)
}

fn apply_shared_option(
    options: &mut Options,
    option: &str,
    values: &mut impl Iterator<Item = OsString>,
) -> Result<(), String> {
    match option {
        "--summary" => options.summary = true,
        "--list" => options.purpose = Purpose::List,
        "--explain" => options.purpose = Purpose::Explain(value_of(option, values)?.into()),
        _ => return Err(format!("unknown option {}", name_of(option))),
    }
    Ok(())
}

/// Reads one option, taking its value from `values` if it has one.
fn apply_option(
    rule: &mut Rule,
    option: &str,
    values: &mut impl Iterator<Item = OsString>,
) -> Result<(), String> {
    match option {
        "-w" | "--watch" => rule.paths.push(value_of(option, values)?.into()),
        "-i" | "--ignore" => rule.ignore_patterns.push(text_value_of(option, values)?),
        "--exts" => rule.extensions.extend(extensions_of(option, values)?),
        "--events" => rule.change_kinds.extend(change_kinds_of(option, values)?),
        "--no-default-ignores" => rule.default_ignores = DefaultIgnores::Disabled,
        "--wait-for-removed" => rule.wait_for_removed = true,
        "--on-busy" => rule.on_busy = parsed_value_of(option, values, rule::parse_on_busy)?,
        "--signal" => rule.stop_signal = parsed_value_of(option, values, Signal::parse)?,
        "--reload-signal" => {
            rule.reload_signal = Some(parsed_value_of(option, values, Signal::parse)?);
        }
        "--poll" => {
            let parse = |text: &str| parse_number(text).and_then(rule::poll_interval_from);
            rule.poll = Some(parsed_value_of(option, values, parse)?);
        }
        "--timeout" => {
            let parse = |text: &str| parse_number(text).and_then(rule::timeout_from);
            rule.timeout = Some(parsed_value_of(option, values, parse)?);
        }
        "--postpone" => rule.postpone = true,
        "--debounce" => rule.debounce = parsed_value_of(option, values, parse_duration)?,
        "--grace" => rule.grace = parsed_value_of(option, values, parse_duration)?,
        "--quiet" => rule.quiet = true,
        "--notify" => rule.notify = true,
        "--on-success" => rule.on_success = Some(CommandLine::shell(&text_value_of(option, values)?)),
        "--on-failure" => rule.on_failure = Some(CommandLine::shell(&text_value_of(option, values)?)),
        "--no-placeholders" => rule.placeholders = Placeholders::Disabled,
        "--clear" => rule.clear = true,
        _ => return Err(format!("unknown option {}", name_of(option))),
    }
    Ok(())
}

/// Without an attached value, which may be a secret that was meant for the command.
fn name_of(option: &str) -> String {
    format!("{:?}", option.split_once('=').map_or(option, |(name, _)| name))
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

fn parsed_value_of<T>(
    option: &str,
    values: &mut impl Iterator<Item = OsString>,
    parse: impl Fn(&str) -> Result<T, String>,
) -> Result<T, String> {
    parse(&text_value_of(option, values)?).map_err(|problem| format!("{option}: {problem}"))
}

fn parse_duration(text: &str) -> Result<Duration, String> {
    parse_number(text).and_then(rule::duration_from)
}

fn parse_number(text: &str) -> Result<u64, String> {
    text.parse().map_err(|_| format!("{text:?} is not a number"))
}

fn extensions_of(option: &str, values: &mut impl Iterator<Item = OsString>) -> Result<Vec<String>, String> {
    parsed_value_of(option, values, |list| list.split(',').map(rule::parse_extension).collect())
}

fn change_kinds_of(
    option: &str,
    values: &mut impl Iterator<Item = OsString>,
) -> Result<Vec<ChangeKind>, String> {
    parsed_value_of(option, values, |list| list.split(',').map(rule::parse_change_kind).collect())
}
