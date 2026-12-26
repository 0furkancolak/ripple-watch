//! What one rule watches and runs, no matter whether it comes from the command line or a file.

use std::ffi::OsString;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::ignore_rules::DEFAULT_PATTERNS;
use crate::launch;
use crate::placeholders;
use crate::signal::Signal;

const DEFAULT_DEBOUNCE: Duration = Duration::from_millis(100);
const DEFAULT_GRACE: Duration = Duration::from_secs(5);
const MAX_MILLISECONDS: u64 = 10 * 60 * 1000;
/// Faster polling keeps the processor busy for nothing.
const MIN_POLL_MILLISECONDS: u64 = 50;
const MAX_TIMEOUT_MILLISECONDS: u64 = 24 * 60 * 60 * 1000;

/// Everything that runs side by side in one process.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    pub rules: Vec<Rule>,
    pub order: Order,
    pub options: Options,
}

#[derive(Debug, Default, PartialEq)]
pub enum Purpose {
    #[default]
    Watch,
    /// Show the watched files.
    List,
    /// Tell why a path counts or not.
    Explain(PathBuf),
}

/// Where events are written as JSON.
#[derive(Clone, Debug, PartialEq)]
pub enum LogTarget {
    Stdout,
    File(PathBuf),
}

/// What happened to a file between two runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChangeKind {
    Create,
    Remove,
    Change,
}

/// Applies to all rules and is always given on the command line.
#[derive(Debug, Default, PartialEq)]
pub struct Options {
    pub purpose: Purpose,
    pub json: Option<LogTarget>,
    pub summary: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Order {
    #[default]
    Parallel,
    /// One command at a time, in the order of the rules.
    Sequential,
}

#[derive(Debug, PartialEq)]
pub struct Rule {
    /// Only rules from a file have one.
    pub name: Option<String>,
    pub paths: Vec<PathBuf>,
    pub default_ignores: DefaultIgnores,
    pub ignore_patterns: Vec<String>,
    /// Without the leading dot. Empty means that every file counts.
    pub extensions: Vec<String>,
    /// Empty means that every kind counts.
    pub change_kinds: Vec<ChangeKind>,
    pub wait_for_removed: bool,
    /// Look at the files this often instead of relying on the system.
    pub poll: Option<Duration>,
    pub on_busy: OnBusy,
    pub postpone: bool,
    pub debounce: Duration,
    pub grace: Duration,
    /// Asks the command to end, before SIGKILL.
    pub stop_signal: Signal,
    /// Sent to a running command instead of restarting it.
    pub reload_signal: Option<Signal>,
    pub timeout: Option<Duration>,
    pub clear: bool,
    pub placeholders: Placeholders,
    /// Shows the command's output only if it fails.
    pub quiet: bool,
    pub notify: bool,
    pub on_success: Option<CommandLine>,
    pub on_failure: Option<CommandLine>,
    pub command: CommandLine,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CommandLine {
    pub program: OsString,
    pub arguments: Vec<OsString>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DefaultIgnores {
    Enabled,
    Disabled,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placeholders {
    Enabled,
    /// Arguments such as `{path}` reach the command as they are.
    Disabled,
}

/// What a change does while the command is still running.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OnBusy {
    Restart,
    Queue,
    Ignore,
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            name: None,
            paths: Vec::new(),
            default_ignores: DefaultIgnores::Enabled,
            ignore_patterns: Vec::new(),
            extensions: Vec::new(),
            change_kinds: Vec::new(),
            wait_for_removed: false,
            poll: None,
            on_busy: OnBusy::Restart,
            postpone: false,
            debounce: DEFAULT_DEBOUNCE,
            grace: DEFAULT_GRACE,
            stop_signal: Signal::TERM,
            reload_signal: None,
            timeout: None,
            clear: false,
            placeholders: Placeholders::Enabled,
            quiet: false,
            notify: false,
            on_success: None,
            on_failure: None,
            command: CommandLine::default(),
        }
    }
}

impl Rule {
    /// Later patterns win, so the user's own ones can bring a default back with `!`.
    pub fn all_ignore_patterns(&self) -> Vec<String> {
        let defaults: &[&str] = match self.default_ignores {
            DefaultIgnores::Enabled => &DEFAULT_PATTERNS,
            DefaultIgnores::Disabled => &[],
        };
        defaults.iter().map(|pattern| pattern.to_string()).chain(self.ignore_patterns.clone()).collect()
    }

    pub fn needs_changed_files(&self) -> bool {
        self.placeholders == Placeholders::Enabled && placeholders::are_used_in(&self.command)
    }

    pub fn waits_for_first_change(&self) -> bool {
        self.postpone || self.needs_changed_files()
    }

    /// Completes and checks what cannot be judged option by option.
    pub fn finish(self) -> Result<Self, String> {
        if self.command.program.is_empty() {
            return Err("the command is empty".into());
        }
        for hook in [&self.on_success, &self.on_failure].into_iter().flatten() {
            if hook.program.is_empty() {
                return Err("the command after a run is empty".into());
            }
        }
        for command in [Some(&self.command), self.on_success.as_ref(), self.on_failure.as_ref()] {
            command.map_or(Ok(()), launch::check)?;
        }
        if cfg!(windows) && self.reload_signal.is_some() {
            return Err(
                "Windows has no signal that reloads a program, so a reload signal cannot be used there"
                    .into(),
            );
        }
        if self.reload_signal.is_some() && self.on_busy != OnBusy::Restart {
            return Err("a reload signal replaces a restart and does not work with queue or ignore".into());
        }
        if self.placeholders == Placeholders::Enabled {
            placeholders::check(&self.command)?;
        }
        Ok(self.with_default_path())
    }

    pub fn with_default_path(mut self) -> Self {
        if self.paths.is_empty() {
            self.paths.push(PathBuf::from("."));
        }
        self
    }
}

impl Options {
    /// For leaving the directory that the paths are relative to.
    pub fn resolve_paths(&mut self, directory: &Path) {
        if let Purpose::Explain(path) = &mut self.purpose {
            *path = directory.join(&path);
        }
        if let Some(LogTarget::File(path)) = &mut self.json {
            *path = directory.join(&path);
        }
    }
}

impl CommandLine {
    pub fn shell(script: &str) -> Self {
        launch::shell(script)
    }
}

pub const ON_BUSY_NAMES: [&str; 3] = ["restart", "queue", "ignore"];
pub const CHANGE_KIND_NAMES: [&str; 3] = ["create", "remove", "change"];

pub fn parse_order(text: &str) -> Result<Order, String> {
    match text {
        "parallel" => Ok(Order::Parallel),
        "sequential" => Ok(Order::Sequential),
        other => Err(format!("{other:?} is not one of parallel, sequential")),
    }
}

pub fn parse_on_busy(text: &str) -> Result<OnBusy, String> {
    match text {
        "restart" => Ok(OnBusy::Restart),
        "queue" => Ok(OnBusy::Queue),
        "ignore" => Ok(OnBusy::Ignore),
        other => Err(format!("{other:?} is not one of {}", ON_BUSY_NAMES.join(", "))),
    }
}

pub fn parse_change_kind(text: &str) -> Result<ChangeKind, String> {
    match text {
        "create" => Ok(ChangeKind::Create),
        "remove" => Ok(ChangeKind::Remove),
        "change" => Ok(ChangeKind::Change),
        other => Err(format!("{other:?} is not one of {}", CHANGE_KIND_NAMES.join(", "))),
    }
}

pub fn parse_extension(text: &str) -> Result<String, String> {
    match text.strip_prefix('.').unwrap_or(text) {
        "" => Err("an extension is empty".into()),
        // Only the part after the last dot is an extension, `tar.gz` would never match.
        extension if extension.contains('.') || extension.contains(std::path::is_separator) => {
            Err(format!("{extension:?} is not an extension"))
        }
        extension => Ok(extension.to_string()),
    }
}

pub fn duration_from(milliseconds: u64) -> Result<Duration, String> {
    duration_within(milliseconds, 0..=MAX_MILLISECONDS)
}

/// Builds and test suites may take long.
pub fn timeout_from(milliseconds: u64) -> Result<Duration, String> {
    duration_within(milliseconds, 1..=MAX_TIMEOUT_MILLISECONDS)
}

pub fn poll_interval_from(milliseconds: u64) -> Result<Duration, String> {
    duration_within(milliseconds, MIN_POLL_MILLISECONDS..=MAX_MILLISECONDS)
}

fn duration_within(milliseconds: u64, range: RangeInclusive<u64>) -> Result<Duration, String> {
    if range.contains(&milliseconds) {
        return Ok(Duration::from_millis(milliseconds));
    }
    let (start, end) = range.into_inner();
    Err(format!("{milliseconds} is not a number of milliseconds from {start} to {end}"))
}
