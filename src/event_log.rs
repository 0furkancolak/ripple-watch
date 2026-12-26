//! Tells other programs about the runs, with one JSON object per line.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use crate::changed_paths::ChangedPaths;
use crate::json::Object;
use crate::outcome::Outcome;
use crate::report;
use crate::resolved_path::resolve;
use crate::rule::{LogTarget, Rule};
use crate::signal::Signal;

pub struct EventLog {
    target: Target,
    /// Must not count as a change if it is inside of a watched directory.
    pub path: Option<PathBuf>,
    has_failed: AtomicBool,
}

enum Target {
    Nothing,
    Stdout,
    /// Opened for appending, so that lines of several threads do not overwrite each other.
    File(File),
}

/// Paths and the program are named, but never the arguments, which may hold secrets.
pub enum Event<'a> {
    Started {
        program: &'a str,
        changed: &'a ChangedPaths,
    },
    Reloaded {
        signal: Signal,
        changed: &'a ChangedPaths,
    },
    Ended {
        outcome: Outcome,
        duration: Duration,
    },
    /// Cut short by a change, the user or the end of the program.
    Stopped {
        duration: Duration,
    },
    HookEnded {
        outcome: Outcome,
    },
}

impl EventLog {
    pub fn open(target: Option<&LogTarget>) -> io::Result<Self> {
        let (target, path) = match target {
            None => (Target::Nothing, None),
            Some(LogTarget::Stdout) => (Target::Stdout, None),
            Some(LogTarget::File(path)) => (Target::File(open_file(path)?), Some(resolve(path)?)),
        };
        Ok(Self { target, path, has_failed: AtomicBool::new(false) })
    }

    pub fn write(&self, rule: &Rule, event: &Event) {
        if matches!(self.target, Target::Nothing) {
            return;
        }
        let line = describe(rule, event) + "\n";
        let result = match &self.target {
            Target::Nothing => Ok(()),
            Target::Stdout => io::stdout().lock().write_all(line.as_bytes()),
            Target::File(file) => (&*file).write_all(line.as_bytes()),
        };
        if let Err(error) = result
            && !self.has_failed.swap(true, Ordering::Relaxed)
        {
            report::warning(&format!("cannot write the event log: {error}"));
        }
    }
}

fn open_file(path: &Path) -> io::Result<File> {
    // Opening a pipe without a reader would block forever.
    if fs::metadata(path).is_ok_and(|metadata| !metadata.is_file()) {
        return Err(io::Error::other("is not a regular file, `-` stands for the standard output"));
    }
    File::options().append(true).create(true).open(path)
}

fn describe(rule: &Rule, event: &Event) -> String {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    let mut object = Object::new().number("time_ms", milliseconds(now));
    if let Some(name) = &rule.name {
        object = object.text("rule", name);
    }
    let object = match event {
        Event::Started { program, changed } => {
            add_changes(object.text("event", "started").text("program", program), changed)
        }
        Event::Reloaded { signal, changed } => {
            add_changes(object.text("event", "reloaded").text("signal", &signal.to_string()), changed)
        }
        Event::Ended { outcome, duration } => add_outcome(object.text("event", "ended"), *outcome)
            .number("duration_ms", milliseconds(*duration)),
        Event::Stopped { duration } => object
            .text("event", "ended")
            .text("result", "stopped")
            .number("duration_ms", milliseconds(*duration)),
        Event::HookEnded { outcome } => add_outcome(object.text("event", "hook-ended"), *outcome),
    };
    object.finish()
}

fn add_changes(object: Object, changed: &ChangedPaths) -> Object {
    let paths = changed.paths().map(|path| path.to_string_lossy().into_owned());
    object.list("changed", paths).flag("truncated", changed.is_truncated())
}

fn add_outcome(object: Object, outcome: Outcome) -> Object {
    let result = match outcome {
        _ if outcome.is_success() => "succeeded",
        Outcome::Exited(_) => "failed",
        Outcome::TimedOut => "timed-out",
        Outcome::NotStarted => "not-started",
    };
    object.text("result", result).number("exit_code", outcome.exit_code().into())
}

fn milliseconds(duration: Duration) -> i64 {
    duration.as_millis().try_into().unwrap_or(i64::MAX)
}
