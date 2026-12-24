//! Starts and stops the command, reports on it and remembers when it was active.

use std::ffi::OsStr;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use crate::cli::Config;
use crate::process::{Run, StopOutcome};
use crate::report;
use crate::start_mark::{self, StartMark};

pub struct Runner<'a> {
    config: &'a Config,
    late_event_window: Duration,
    start_mark: StartMark,
    started: Instant,
    /// The latest moment at which something of an earlier run was still active.
    active_until: Option<SystemTime>,
    run: Option<Run>,
}

impl<'a> Runner<'a> {
    pub fn new(config: &'a Config, late_event_window: Duration) -> Self {
        Self {
            config,
            late_event_window,
            start_mark: StartMark::place(late_event_window),
            started: Instant::now(),
            active_until: None,
            run: None,
        }
    }

    pub fn is_active(&self) -> bool {
        self.run.is_some()
    }

    pub fn time_since_start(&self) -> Duration {
        self.started.elapsed()
    }

    /// True if the change is older than the latest start, so that run has already seen it.
    pub fn has_seen(&self, path: &Path) -> bool {
        self.start_mark.is_later_than_change_of(path)
    }

    /// True if the path was changed while the command was active, even if that is reported late.
    pub fn was_active_at_change_of(&self, path: &Path) -> bool {
        self.is_active()
            || self.active_until.is_some_and(|end| {
                start_mark::change_time(path).is_some_and(|change_time| change_time <= end)
            })
    }

    /// Everything that changed before this call counts as seen by the next run.
    pub fn prepare_start(&mut self) {
        self.start_mark = StartMark::place(self.late_event_window);
    }

    pub fn start(&mut self) {
        let program = &self.config.program;
        report::info(&format!("running {}", describe_program(program)));
        self.started = Instant::now();
        match Run::start(program, &self.config.arguments) {
            Ok(run) => self.run = Some(run),
            // The next change may bring the program back, for example a script or a build result.
            Err(error) => report::error(&format!("cannot start {program:?}: {error}; waiting for a change")),
        }
    }

    /// Notices and reports the end of the command.
    pub fn check(&mut self) {
        let Some(run) = &mut self.run else {
            return;
        };
        match run.take_exit_status() {
            Ok(Some(status)) => report::info(&format!("command ended: {status}")),
            Ok(None) => {}
            Err(error) => report::warning(&format!("cannot read the exit status: {error}")),
        }
        if run.is_gone() {
            self.set_inactive();
        }
    }

    pub fn stop(&mut self) {
        // Reports the status of a command that has just ended on its own.
        self.check();
        let Some(run) = self.run.take() else {
            return;
        };
        match run.stop(self.config.grace) {
            StopOutcome::Terminated => report::info("previous run stopped"),
            StopOutcome::Killed => report::info("previous run killed after the grace period"),
            StopOutcome::Survived => {
                report::warning("some processes of the previous run could not be stopped");
            }
        }
        self.set_inactive();
    }

    fn set_inactive(&mut self) {
        self.run = None;
        self.active_until = Some(SystemTime::now());
    }
}

/// Quotes only what would be ambiguous or unsafe to print as it is. Meant for the program name:
/// arguments may hold secrets and must not be printed.
fn describe_program(program: &OsStr) -> String {
    let is_plain = |character: char| character.is_alphanumeric() || "-_=+./,:@%".contains(character);
    match program.to_str() {
        Some(text) if !text.is_empty() && text.chars().all(is_plain) => text.to_string(),
        _ => format!("{program:?}"),
    }
}
