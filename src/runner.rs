//! Starts and stops the command, reports on it and remembers when it was active.

use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use crate::changed_paths::{ChangedPaths, Variable};
use crate::event_log::Event;
use crate::history::History;
use crate::notification;
use crate::outcome::{self, Outcome};
use crate::output::{Capture, Style};
use crate::placeholders;
use crate::process::{Run, StopOutcome};
use crate::report;
use crate::rule::{CommandLine, Rule};
use crate::shared::Member;
use crate::signal::Signal;
use crate::start_mark::{Evidence, StartMark};
use crate::terminal;

pub struct Runner<'a> {
    rule: &'a Rule,
    member: Member<'a>,
    style: Style,
    late_event_window: Duration,
    start_mark: StartMark,
    command: Option<Job>,
    /// Runs after the command, which may have left background processes behind.
    hook: Option<Job>,
    /// The latest moment at which a job was at work, apart from what it left in the background.
    busy_until: Option<SystemTime>,
    /// Changes given to a run that has not finished on its own yet.
    unprocessed: ChangedPaths,
    /// Changes given to the latest run.
    latest: ChangedPaths,
    history: History,
}

struct Job {
    run: Run,
    capture: Capture,
    started: Instant,
    /// False once only background processes are left.
    is_at_work: bool,
}

impl<'a> Runner<'a> {
    pub fn new(rule: &'a Rule, member: Member<'a>, style: Style, late_event_window: Duration) -> Self {
        Self {
            rule,
            member,
            style,
            late_event_window,
            start_mark: StartMark::place(late_event_window),
            command: None,
            hook: None,
            busy_until: None,
            unprocessed: ChangedPaths::default(),
            latest: ChangedPaths::default(),
            history: History::default(),
        }
    }

    pub fn is_active(&self) -> bool {
        self.command.is_some() || self.hook.is_some()
    }

    pub fn is_busy(&self) -> bool {
        self.is_command_at_work() || self.hook.as_ref().is_some_and(|hook| hook.is_at_work)
    }

    pub fn is_command_at_work(&self) -> bool {
        self.command.as_ref().is_some_and(|command| command.is_at_work)
    }

    /// True if the change is older than the latest start, so that run has already seen it.
    pub fn has_seen(&self, path: &Path, evidence: Evidence) -> bool {
        // Every start comes with a scan, so a later one only finds news.
        matches!(evidence, Evidence::Timestamps) && self.start_mark.is_later_than_change_of(path)
    }

    pub fn was_busy_at_change_of(&self, path: &Path, evidence: Evidence) -> bool {
        self.is_busy() || self.busy_until.is_some_and(|end| evidence.allows_change_before(path, end))
    }

    pub fn latest(&self) -> &ChangedPaths {
        &self.latest
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    /// Everything that changed before this call counts as seen by the next run.
    pub fn prepare_start(&mut self) {
        self.start_mark = StartMark::place(self.late_event_window);
    }

    pub fn start(&mut self, changed: ChangedPaths) {
        if self.rule.clear {
            terminal::clear();
        }
        let program = &self.rule.command.program;
        let description = describe_program(program);
        report::info(&format!("running {description}"));
        self.log(&Event::Started { program: &description, changed: &changed });
        self.latest = changed.clone();
        match self.start_command(&changed) {
            Ok(command) => {
                self.command = Some(command);
                self.unprocessed = changed;
                self.member.set_active();
            }
            Err(error) => {
                // The next change may bring the program back, for example a script or a build result.
                report::error(&format!("cannot start {program:?}: {error}; waiting for a change"));
                self.finish(Outcome::NotStarted, Duration::ZERO);
            }
        }
    }

    fn log(&self, event: &Event) {
        self.member.shared.log.write(self.rule, event);
    }

    fn start_command(&self, changed: &ChangedPaths) -> io::Result<Job> {
        let mut environment = changed.to_environment().to_vec();
        environment.extend(outcome::empty_environment());
        let style = if self.rule.quiet { self.style.clone().hold() } else { self.style.clone() };
        if self.rule.needs_changed_files() {
            let command = placeholders::fill(&self.rule.command, &changed.existing_files());
            return Job::start(&command, &environment, &style);
        }
        Job::start(&self.rule.command, &environment, &style)
    }

    /// Notices and reports the end of the command and of what follows it.
    pub fn check(&mut self) {
        if let Some(command) = &mut self.command
            && let Some(outcome) = command.take_outcome()
        {
            let duration = command.started.elapsed();
            if !outcome.is_success() {
                command.capture.release();
            }
            report::info(&format!("command ended: {outcome} after {duration:.1?}"));
            self.finish(outcome, duration);
        }
        if let Some(hook) = &mut self.hook
            && let Some(outcome) = hook.take_outcome()
        {
            report_hook(outcome);
            self.log(&Event::HookEnded { outcome });
            self.busy_until = Some(SystemTime::now());
        }
        self.forget_ended_jobs();
        self.stop_overdue_job();
    }

    /// Follows every run that was not cut short by a change.
    fn finish(&mut self, outcome: Outcome, duration: Duration) {
        self.unprocessed = ChangedPaths::default();
        self.busy_until = Some(SystemTime::now());
        self.log(&Event::Ended { outcome, duration });
        if self.rule.notify {
            self.notify(outcome);
        }
        self.history.add(outcome, duration);
        self.start_hook(outcome, duration);
    }

    fn start_hook(&mut self, outcome: Outcome, duration: Duration) {
        let hook = if outcome.is_success() { &self.rule.on_success } else { &self.rule.on_failure };
        let Some(command) = hook else {
            return;
        };
        let mut environment = self.latest.to_environment().to_vec();
        environment.extend(outcome.to_environment(duration));
        match Job::start(command, &environment, &self.style) {
            Ok(job) => {
                self.hook = Some(job);
                self.member.set_active();
            }
            Err(error) => report::warning(&format!("cannot start {:?}: {error}", command.program)),
        }
    }

    /// Announces every failure, but a success only if it is news.
    fn notify(&self, outcome: Outcome) {
        let program = describe_program(&self.rule.command.program);
        let has_failed_before = self.history.latest_outcome().is_some_and(|previous| !previous.is_success());
        let text = match outcome.is_success() {
            true if !has_failed_before => return,
            true => format!("{program} works again"),
            false => format!("{program} failed: {outcome}"),
        };
        let title = match &self.rule.name {
            Some(name) => format!("ripple-watch: {name}"),
            None => "ripple-watch".to_string(),
        };
        if let Err(error) = notification::show(&title, &text) {
            report::warning(&format!("cannot show a notification: {error}"));
        }
    }

    fn forget_ended_jobs(&mut self) {
        if !self.is_active() {
            return;
        }
        for job in [&mut self.command, &mut self.hook] {
            if job.as_mut().is_some_and(|job| job.run.is_gone()) {
                *job = None;
            }
        }
        if !self.is_active() {
            self.member.set_inactive();
        }
    }

    fn stop_overdue_job(&mut self) {
        let Some(timeout) = self.rule.timeout else {
            return;
        };
        if let Some(command) = self.command.take_if(|command| command.is_overdue(timeout)) {
            let duration = command.started.elapsed();
            report::warning(&format!("command timed out after {duration:.1?}"));
            let capture = self.stop_job(command);
            capture.release();
            self.finish(Outcome::TimedOut, duration);
        }
        if let Some(hook) = self.hook.take_if(|hook| hook.is_overdue(timeout)) {
            self.stop_job(hook);
            report_hook(Outcome::TimedOut);
            self.log(&Event::HookEnded { outcome: Outcome::TimedOut });
        }
        if !self.is_active() {
            self.member.set_inactive();
        }
    }

    /// Tells the running command to take the changes in by itself.
    pub fn reload(&mut self, signal: Signal, changed: &ChangedPaths) {
        if let Some(command) = &mut self.command {
            match command.run.signal_leader(signal) {
                Ok(()) => {
                    report::info(&format!("sent {signal} to the command"));
                    self.log(&Event::Reloaded { signal, changed });
                }
                Err(error) => report::warning(&format!("cannot send {signal}: {error}")),
            }
            self.member.set_active();
        }
    }

    /// Returns the changes that the command did not get to deal with completely.
    pub fn stop(&mut self) -> ChangedPaths {
        // Reports the status of a command that has just ended on its own.
        self.check();
        if let Some(command) = self.command.as_ref().filter(|command| command.is_at_work) {
            let duration = command.started.elapsed();
            self.log(&Event::Stopped { duration });
        }
        if self.is_active() {
            for job in [self.command.take(), self.hook.take()].into_iter().flatten() {
                self.stop_job(job);
            }
            self.member.set_inactive();
        }
        std::mem::take(&mut self.unprocessed)
    }

    fn stop_job(&mut self, job: Job) -> Capture {
        let outcome = job.run.stop(self.rule.stop_signal, self.rule.grace);
        job.capture.drain();
        match outcome {
            StopOutcome::Terminated => report::info("previous run stopped"),
            StopOutcome::Killed => report::info("previous run killed after the grace period"),
            StopOutcome::Survived => {
                report::warning("some processes of the previous run could not be stopped");
            }
        }
        if job.is_at_work {
            self.busy_until = Some(SystemTime::now());
        }
        job.capture
    }
}

impl Job {
    fn start(command: &CommandLine, environment: &[Variable], style: &Style) -> io::Result<Self> {
        let (sinks, capture) = style.open()?;
        let run = Run::start(command, environment, sinks)?;
        Ok(Self { run, capture, started: Instant::now(), is_at_work: true })
    }

    /// Returns the end of the program once. Its background processes may go on.
    fn take_outcome(&mut self) -> Option<Outcome> {
        let status = match self.run.take_exit_status() {
            Ok(status) => status?,
            Err(error) => {
                report::warning(&format!("cannot read the exit status: {error}"));
                self.is_at_work = false;
                return None;
            }
        };
        self.is_at_work = false;
        self.capture.drain();
        Some(Outcome::Exited(status))
    }

    fn is_overdue(&self, timeout: Duration) -> bool {
        self.is_at_work && self.started.elapsed() >= timeout
    }
}

/// Success goes without saying.
fn report_hook(outcome: Outcome) {
    if !outcome.is_success() {
        report::warning(&format!("the command after the run ended: {outcome}"));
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
