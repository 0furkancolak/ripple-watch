//! Starts and stops the command, reports on it and remembers when it was active.

use std::ffi::OsStr;
use std::io::{self, IsTerminal, Write};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use crate::changed_paths::ChangedPaths;
use crate::output::{Capture, Style};
use crate::placeholders;
use crate::process::{Run, StopOutcome};
use crate::report;
use crate::rule::Rule;
use crate::shared::Member;
use crate::signal::Signal;
use crate::start_mark::{self, StartMark};

/// Clears the screen and the scrollback and moves to the top left corner.
const CLEAR_TERMINAL: &str = "\x1b[2J\x1b[3J\x1b[H";

pub struct Runner<'a> {
    rule: &'a Rule,
    member: Member<'a>,
    style: Style,
    late_event_window: Duration,
    start_mark: StartMark,
    started: Instant,
    /// The latest moment at which an earlier command ran, apart from what it left in the background.
    busy_until: Option<SystemTime>,
    is_busy: bool,
    /// Changes given to a run that has not finished on its own yet.
    unprocessed: ChangedPaths,
    /// Changes given to the latest run.
    latest: ChangedPaths,
    run: Option<Run>,
    capture: Capture,
}

impl<'a> Runner<'a> {
    pub fn new(rule: &'a Rule, member: Member<'a>, style: Style, late_event_window: Duration) -> Self {
        Self {
            rule,
            member,
            style,
            late_event_window,
            start_mark: StartMark::place(late_event_window),
            started: Instant::now(),
            busy_until: None,
            is_busy: false,
            unprocessed: ChangedPaths::default(),
            latest: ChangedPaths::default(),
            run: None,
            capture: Capture::default(),
        }
    }

    pub fn is_active(&self) -> bool {
        self.run.is_some()
    }

    pub fn is_busy(&self) -> bool {
        self.is_busy
    }

    /// True if the change is older than the latest start, so that run has already seen it.
    pub fn has_seen(&self, path: &Path) -> bool {
        self.start_mark.is_later_than_change_of(path)
    }

    pub fn was_busy_at_change_of(&self, path: &Path) -> bool {
        self.is_busy || changed_before(path, self.busy_until)
    }

    pub fn latest(&self) -> &ChangedPaths {
        &self.latest
    }

    /// Everything that changed before this call counts as seen by the next run.
    pub fn prepare_start(&mut self) {
        self.start_mark = StartMark::place(self.late_event_window);
    }

    pub fn start(&mut self, changed: ChangedPaths) {
        if self.rule.clear {
            clear_terminal();
        }
        let program = &self.rule.command.program;
        report::info(&format!("running {}", describe_program(program)));
        self.started = Instant::now();
        match self.start_process(&changed) {
            Ok(()) => {
                self.is_busy = true;
                self.member.set_active();
            }
            // The next change may bring the program back, for example a script or a build result.
            Err(error) => report::error(&format!("cannot start {program:?}: {error}; waiting for a change")),
        }
        self.latest = changed.clone();
        self.unprocessed = changed;
    }

    fn start_process(&mut self, changed: &ChangedPaths) -> io::Result<()> {
        let (sinks, capture) = self.style.open()?;
        let environment = changed.to_environment();
        let run = if self.rule.needs_changed_files() {
            let command = placeholders::fill(&self.rule.command, &changed.existing_files());
            Run::start(&command, &environment, sinks)?
        } else {
            Run::start(&self.rule.command, &environment, sinks)?
        };
        self.run = Some(run);
        self.capture = capture;
        Ok(())
    }

    /// Notices and reports the end of the command.
    pub fn check(&mut self) {
        let Some(run) = &mut self.run else {
            return;
        };
        match run.take_exit_status() {
            Ok(None) => {}
            Ok(Some(status)) => {
                self.capture.drain();
                report::info(&format!("command ended: {status} after {:.1?}", self.started.elapsed()));
                self.unprocessed = ChangedPaths::default();
                self.set_idle();
            }
            Err(error) => {
                report::warning(&format!("cannot read the exit status: {error}"));
                self.set_idle();
            }
        }
        if self.run.as_mut().is_some_and(Run::is_gone) {
            self.set_inactive();
        }
        if self.is_overdue() {
            self.end_overdue_run();
        }
    }

    fn is_overdue(&self) -> bool {
        self.is_busy && self.rule.timeout.is_some_and(|timeout| self.started.elapsed() >= timeout)
    }

    fn end_overdue_run(&mut self) {
        report::warning(&format!("command timed out after {:.1?}", self.started.elapsed()));
        if let Some(run) = self.run.take() {
            self.stop_run(run);
        }
        self.unprocessed = ChangedPaths::default();
    }

    /// Tells the running command to take the changes in by itself.
    pub fn reload(&mut self, signal: Signal) {
        if let Some(run) = &mut self.run {
            match run.signal_leader(signal) {
                Ok(()) => report::info(&format!("sent {signal} to the command")),
                Err(error) => report::warning(&format!("cannot send {signal}: {error}")),
            }
            self.member.set_active();
        }
    }

    /// Returns the changes that the command did not get to deal with completely.
    pub fn stop(&mut self) -> ChangedPaths {
        // Reports the status of a command that has just ended on its own.
        self.check();
        if let Some(run) = self.run.take() {
            self.stop_run(run);
        }
        std::mem::take(&mut self.unprocessed)
    }

    fn stop_run(&mut self, run: Run) {
        let outcome = run.stop(self.rule.stop_signal, self.rule.grace);
        self.capture.drain();
        match outcome {
            StopOutcome::Terminated => report::info("previous run stopped"),
            StopOutcome::Killed => report::info("previous run killed after the grace period"),
            StopOutcome::Survived => {
                report::warning("some processes of the previous run could not be stopped");
            }
        }
        self.set_inactive();
    }

    fn set_idle(&mut self) {
        if self.is_busy {
            self.is_busy = false;
            self.busy_until = Some(SystemTime::now());
        }
    }

    fn set_inactive(&mut self) {
        self.set_idle();
        self.run = None;
        self.member.set_inactive();
    }
}

fn changed_before(path: &Path, end: Option<SystemTime>) -> bool {
    end.is_some_and(|end| start_mark::change_time(path).is_some_and(|change_time| change_time <= end))
}

fn clear_terminal() {
    let mut stdout = io::stdout();
    if stdout.is_terminal() {
        // Not worth stopping for, the run itself matters more.
        let _ = stdout.write_all(CLEAR_TERMINAL.as_bytes()).and_then(|()| stdout.flush());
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
