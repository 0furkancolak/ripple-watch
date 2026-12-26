//! How a run ended.

use std::ffi::OsString;
use std::fmt;
use std::process::ExitStatus;
use std::time::Duration;

use crate::changed_paths::Variable;

const EXIT_CODE_VARIABLE: &str = "RIPPLE_WATCH_EXIT_CODE";
const DURATION_VARIABLE: &str = "RIPPLE_WATCH_DURATION_MS";

/// The numbers that shells and `timeout` use.
const TIMED_OUT_CODE: i32 = 124;
const NOT_STARTED_CODE: i32 = 127;
#[cfg(unix)]
const SIGNAL_CODE_BASE: i32 = 128;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Exited(ExitStatus),
    TimedOut,
    NotStarted,
}

impl Outcome {
    pub fn is_success(self) -> bool {
        matches!(self, Self::Exited(status) if status.success())
    }

    pub fn exit_code(self) -> i32 {
        match self {
            Self::Exited(status) => exit_code_of(status),
            Self::TimedOut => TIMED_OUT_CODE,
            Self::NotStarted => NOT_STARTED_CODE,
        }
    }

    /// For the command that follows a run.
    pub fn to_environment(self, duration: Duration) -> [Variable; 2] {
        let text = |value: String| Some(OsString::from(value));
        [
            (EXIT_CODE_VARIABLE, text(self.exit_code().to_string())),
            (DURATION_VARIABLE, text(duration.as_millis().to_string())),
        ]
    }
}

#[cfg(unix)]
fn exit_code_of(status: ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt;

    match status.signal() {
        Some(signal) => SIGNAL_CODE_BASE + signal,
        None => status.code().unwrap_or_default(),
    }
}

/// Every program has an exit code there, even one that was killed.
#[cfg(windows)]
fn exit_code_of(status: ExitStatus) -> i32 {
    status.code().unwrap_or_default()
}

/// Keeps the values of an outer ripple-watch away from the command.
pub fn empty_environment() -> [Variable; 2] {
    [(EXIT_CODE_VARIABLE, None), (DURATION_VARIABLE, None)]
}

impl fmt::Display for Outcome {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Exited(status) => status.fmt(formatter),
            Self::TimedOut => formatter.write_str("timed out"),
            Self::NotStarted => formatter.write_str("cannot start"),
        }
    }
}
