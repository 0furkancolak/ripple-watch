//! Reads rules from a TOML file.
//!
//! Commands may hold secrets, so error messages never quote the file.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::rule::{self, CommandLine, DefaultIgnores, Options, Order, Placeholders, Plan, Rule};
use crate::signal::Signal;

#[cfg(test)]
mod tests;

pub const DEFAULT_NAME: &str = "ripple-watch.toml";
const MAX_BYTES: u64 = 1024 * 1024;
/// Every rule has its own thread and its own connection to the operating system.
const MAX_RULES: usize = 64;
const MAX_NAME_LENGTH: usize = 40;

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
struct FileContent {
    order: Option<String>,
    #[serde(default)]
    rule: Vec<RuleContent>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
struct RuleContent {
    name: String,
    command: CommandContent,
    #[serde(default)]
    watch: Vec<PathBuf>,
    #[serde(default)]
    ignore: Vec<String>,
    #[serde(default)]
    exts: Vec<String>,
    #[serde(default)]
    events: Vec<String>,
    #[serde(default = "enabled")]
    default_ignores: bool,
    #[serde(default)]
    wait_for_removed: bool,
    poll: Option<u64>,
    on_busy: Option<String>,
    #[serde(default)]
    postpone: bool,
    debounce: Option<u64>,
    grace: Option<u64>,
    signal: Option<String>,
    reload_signal: Option<String>,
    timeout: Option<u64>,
    #[serde(default)]
    quiet: bool,
    #[serde(default)]
    notify: bool,
    on_success: Option<CommandContent>,
    on_failure: Option<CommandContent>,
    #[serde(default)]
    clear: bool,
    #[serde(default = "enabled")]
    placeholders: bool,
}

#[derive(Deserialize)]
#[serde(untagged, expecting = "expected a string or a list of strings")]
enum CommandContent {
    /// Given to a shell.
    Script(String),
    Words(Vec<String>),
}

fn enabled() -> bool {
    true
}

/// Reads the rules called `names`, or all of them if there are no names.
pub fn load(path: &Path, names: &[String]) -> Result<Plan, String> {
    let describe = |problem: String| format!("{}: {problem}", path.display());
    let mut plan = read_text(path).and_then(|text| parse(&text)).map_err(describe)?;
    if !names.is_empty() {
        check_names(&plan, names).map_err(describe)?;
        plan.rules.retain(|rule| rule.name.as_ref().is_some_and(|name| names.contains(name)));
    }
    Ok(plan)
}

fn read_text(path: &Path) -> Result<String, String> {
    let mut text = String::new();
    let file = File::open(path).map_err(|error| error.to_string())?;
    file.take(MAX_BYTES + 1).read_to_string(&mut text).map_err(|error| error.to_string())?;
    if text.len() as u64 > MAX_BYTES {
        return Err(format!("is larger than {MAX_BYTES} bytes"));
    }
    Ok(text)
}

fn parse(text: &str) -> Result<Plan, String> {
    let content: FileContent = toml::from_str(text).map_err(|error| describe_syntax_error(&error, text))?;
    let order = content
        .order
        .map_or(Ok(Order::default()), |order| rule::parse_order(&order))
        .map_err(|problem| format!("order: {problem}"))?;
    if content.rule.is_empty() {
        return Err("there are no rules, add at least one [[rule]]".into());
    }
    if content.rule.len() > MAX_RULES {
        return Err(format!("there are more than {MAX_RULES} rules"));
    }
    let rules = content.rule.into_iter().map(RuleContent::into_rule).collect::<Result<Vec<_>, _>>()?;
    check_for_duplicates(&rules)?;
    Ok(Plan { rules, order, options: Options::default() })
}

/// The error's own text would quote the line, and messages about a wrong type quote the value.
fn describe_syntax_error(error: &toml::de::Error, text: &str) -> String {
    let start = error.span().map_or(0, |span| span.start);
    let line = text.bytes().take(start).filter(|byte| *byte == b'\n').count() + 1;
    let message = match error.message().rsplit_once(", expected ") {
        Some((found, expected))
            if found.starts_with("invalid type") || found.starts_with("invalid value") =>
        {
            format!("expected {expected}")
        }
        _ => error.message().to_string(),
    };
    format!("line {line}: {message}")
}

fn check_for_duplicates(rules: &[Rule]) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    match rules.iter().flat_map(|rule| &rule.name).find(|name| !seen.insert(*name)) {
        Some(name) => Err(format!("rule {name:?} exists twice")),
        None => Ok(()),
    }
}

fn check_names(plan: &Plan, names: &[String]) -> Result<(), String> {
    let known: Vec<&str> = plan.rules.iter().flat_map(|rule| rule.name.as_deref()).collect();
    match names.iter().find(|name| !known.contains(&name.as_str())) {
        Some(name) => Err(format!("there is no rule {name:?}, only {}", known.join(", "))),
        None => Ok(()),
    }
}

impl RuleContent {
    fn into_rule(self) -> Result<Rule, String> {
        check_name(&self.name)?;
        let name = self.name.clone();
        self.convert().map_err(|problem| format!("rule {name:?}: {problem}"))
    }

    fn convert(self) -> Result<Rule, String> {
        if self.watch.iter().any(|path| path.as_os_str().is_empty()) {
            return Err("watch: a path is empty".into());
        }
        let mut rule = Rule {
            name: Some(self.name),
            paths: self.watch,
            ignore_patterns: self.ignore,
            extensions: read("exts", self.exts.iter().map(|text| rule::parse_extension(text)).collect())?,
            change_kinds: read(
                "events",
                self.events.iter().map(|text| rule::parse_change_kind(text)).collect(),
            )?,
            wait_for_removed: self.wait_for_removed,
            postpone: self.postpone,
            clear: self.clear,
            quiet: self.quiet,
            notify: self.notify,
            on_success: self.on_success.map(CommandContent::into_command_line),
            on_failure: self.on_failure.map(CommandContent::into_command_line),
            command: self.command.into_command_line(),
            ..Rule::default()
        };
        if !self.default_ignores {
            rule.default_ignores = DefaultIgnores::Disabled;
        }
        if !self.placeholders {
            rule.placeholders = Placeholders::Disabled;
        }
        if let Some(poll) = self.poll {
            rule.poll = Some(read("poll", rule::poll_interval_from(poll))?);
        }
        if let Some(on_busy) = self.on_busy {
            rule.on_busy = read("on-busy", rule::parse_on_busy(&on_busy))?;
        }
        if let Some(debounce) = self.debounce {
            rule.debounce = read("debounce", rule::duration_from(debounce))?;
        }
        if let Some(grace) = self.grace {
            rule.grace = read("grace", rule::duration_from(grace))?;
        }
        if let Some(signal) = self.signal {
            rule.stop_signal = read("signal", Signal::parse(&signal))?;
        }
        if let Some(signal) = self.reload_signal {
            rule.reload_signal = Some(read("reload-signal", Signal::parse(&signal))?);
        }
        if let Some(timeout) = self.timeout {
            rule.timeout = Some(read("timeout", rule::timeout_from(timeout))?);
        }
        rule.finish()
    }
}

fn read<T>(key: &str, result: Result<T, String>) -> Result<T, String> {
    result.map_err(|problem| format!("{key}: {problem}"))
}

/// Names are typed on the command line and shown in front of every line of output.
fn check_name(name: &str) -> Result<(), String> {
    let is_plain = |character: char| character.is_alphanumeric() || "-_.:".contains(character);
    let is_valid = !name.is_empty() && !name.starts_with('-') && name.chars().all(is_plain);
    if is_valid && name.chars().count() <= MAX_NAME_LENGTH {
        return Ok(());
    }
    Err(format!(
        "the rule name {name:?} is not made of 1 to {MAX_NAME_LENGTH} letters, digits or the characters -_.:"
    ))
}

impl CommandContent {
    fn into_command_line(self) -> CommandLine {
        match self {
            Self::Script(script) if script.trim().is_empty() => CommandLine::default(),
            Self::Script(script) => CommandLine::shell(&script),
            Self::Words(words) => {
                let mut words = words.into_iter();
                let program = words.next().unwrap_or_default().into();
                CommandLine { program, arguments: words.map(Into::into).collect() }
            }
        }
    }
}
