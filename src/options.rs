//! All options in one place, for reading and for completing them.

use crate::rule::{CHANGE_KIND_NAMES, ON_BUSY_NAMES};
use crate::signal;

#[cfg(test)]
mod tests;

pub struct OptionSpec {
    pub long: &'static str,
    pub short: Option<&'static str>,
    pub value: Value,
    pub scope: Scope,
    pub help: &'static str,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Value {
    None,
    Path,
    Text,
    OneOf(&'static [&'static str]),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scope {
    /// Describes the rule that the command line itself makes up.
    Rule,
    /// Works with `run` as well.
    Shared,
    /// Only for commands that read a file.
    File,
}

const fn option(
    long: &'static str,
    short: Option<&'static str>,
    value: Value,
    scope: Scope,
    help: &'static str,
) -> OptionSpec {
    OptionSpec { long, short, value, scope, help }
}

const SIGNALS: Value = Value::OneOf(&signal::NAMES);

pub const OPTIONS: [OptionSpec; 27] = [
    option("--watch", Some("-w"), Value::Path, Scope::Rule, "File or directory to watch"),
    option("--ignore", Some("-i"), Value::Text, Scope::Rule, "Extra ignore pattern"),
    option("--exts", None, Value::Text, Scope::Rule, "Only files with these extensions"),
    option("--events", None, Value::OneOf(&CHANGE_KIND_NAMES), Scope::Rule, "Only these kinds of change"),
    option("--no-default-ignores", None, Value::None, Scope::Rule, "Also temporary editor files"),
    option("--wait-for-removed", None, Value::None, Scope::Rule, "Wait for a removed directory"),
    option("--poll", None, Value::Text, Scope::Rule, "Look at the files this often"),
    option("--on-busy", None, Value::OneOf(&ON_BUSY_NAMES), Scope::Rule, "What a change does during a run"),
    option("--postpone", None, Value::None, Scope::Rule, "Wait for the first change"),
    option("--debounce", None, Value::Text, Scope::Rule, "Quiet time after a change"),
    option("--signal", None, SIGNALS, Scope::Rule, "Signal that ends the command"),
    option("--grace", None, Value::Text, Scope::Rule, "Time until SIGKILL follows"),
    option("--timeout", None, Value::Text, Scope::Rule, "Stop a run that takes longer"),
    option("--reload-signal", None, SIGNALS, Scope::Rule, "Send this instead of restarting"),
    option("--on-success", None, Value::Text, Scope::Rule, "Shell command after a success"),
    option("--on-failure", None, Value::Text, Scope::Rule, "Shell command after a failure"),
    option("--notify", None, Value::None, Scope::Rule, "Show desktop notifications"),
    option("--quiet", None, Value::None, Scope::Rule, "Show the output of failures only"),
    option("--no-placeholders", None, Value::None, Scope::Rule, "Pass {path} and others as they are"),
    option("--clear", None, Value::None, Scope::Rule, "Clear the terminal before every run"),
    option("--config", None, Value::Path, Scope::File, "File with the rules"),
    option("--list", None, Value::None, Scope::Shared, "Show the watched files"),
    option("--explain", None, Value::Path, Scope::Shared, "Tell why a file is watched or not"),
    option("--json", None, Value::Path, Scope::Shared, "Append events to this file"),
    option("--summary", None, Value::None, Scope::Shared, "Sum the latest runs up at the end"),
    option("--help", Some("-h"), Value::None, Scope::Shared, "Show the help"),
    option("--version", Some("-V"), Value::None, Scope::Rule, "Show the version"),
];

pub fn find(name: &str) -> Option<&'static OptionSpec> {
    OPTIONS.iter().find(|option| option.long == name || option.short == Some(name))
}
