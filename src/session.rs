//! The main loop of one rule: waits for changes and decides when its command runs again.

use std::error::Error;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use notify::Event;

use crate::change_kinds::{Judged, KindFilter};
use crate::changed_paths::ChangedPaths;
use crate::debounce::Debounce;
use crate::loop_guard::{Cause, Certainty, LoopGuard, Slowdown};
use crate::output::Style;
use crate::report;
use crate::rule::{OnBusy, Rule};
use crate::runner::Runner;
use crate::shared::{Member, TurnState};
use crate::signal::Signal;
use crate::start_mark::Evidence;
use crate::suggestion;
use crate::watcher::{self, Backend, Change, FileWatcher, Selection};

#[cfg(test)]
mod tests;

/// How often a running command is checked, for background processes that end without a signal.
const RUN_POLL_INTERVAL: Duration = Duration::from_millis(100);
/// How often the watched directories are checked for having been moved away.
const DIRECTORY_CHECK_INTERVAL: Duration = Duration::from_secs(1);
/// Later events are always trusted, so that a file server with a slow clock does no lasting harm.
const LATE_EVENT_WINDOW: Duration = Duration::from_secs(2);
/// How often a rule asks whether it is its turn.
const TURN_CHECK_INTERVAL: Duration = Duration::from_millis(20);

pub enum Message {
    File(notify::Result<Event>),
    /// Only wakes the loop, which then looks at the command.
    ChildEnded,
    /// The user asked for a run.
    RunNow,
    SetMode(Mode),
    ShowSummary,
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Watching,
    /// Changes are collected, but only the user starts a run.
    Paused,
}

enum Flow {
    Continue,
    Quit,
}

/// Connects a new watcher to `Session::messages`.
type NewBackend = Box<dyn Fn() -> notify::Result<Backend> + Send>;

pub struct Session<'a> {
    rule: &'a Rule,
    member: Member<'a>,
    selection: Selection,
    messages: Receiver<Message>,
    new_backend: NewBackend,
    watcher: FileWatcher,
    /// Set while a watched directory is gone. Only the user can start a run then.
    missing_directory: Option<PathBuf>,
    debounce: Debounce,
    loop_guard: LoopGuard,
    /// Set while the next run is held back because of a suspected loop.
    paused_until: Option<Instant>,
    mode: Mode,
    run_now: bool,
    /// Set after the command was stopped for the sake of an earlier rule.
    is_interrupted: bool,
    /// Set while the next run waits for the commands of other rules.
    waits_for_turn: bool,
    /// `None` if every kind of change counts.
    kind_filter: Option<KindFilter>,
    /// What changed since the latest start.
    changed: ChangedPaths,
    runner: Runner<'a>,
}

/// Starts watching for the rule. The sender is the inbox of the session.
pub fn open<'a>(
    rule: &'a Rule,
    member: Member<'a>,
    style: Style,
) -> Result<(Sender<Message>, Session<'a>), Box<dyn Error>> {
    let (inbox, messages) = mpsc::channel();
    let mut selection = Selection::new(rule)?;
    if let Some(log) = &member.shared.log.path {
        selection.exclude(log.clone());
    }
    let sender = inbox.clone();
    let is_polled = rule.poll.is_some();
    let new_backend = move || {
        if is_polled {
            return Ok(watcher::silent_backend());
        }
        let sender = sender.clone();
        watcher::native_backend(move |event| {
            // The receiver is only gone while the program is ending.
            let _ = sender.send(Message::File(event));
        })
    };
    let runner = Runner::new(rule, member, style, LATE_EVENT_WINDOW);
    let session = Session::new(rule, member, selection, Box::new(new_backend), messages, runner)?;
    Ok((inbox, session))
}

impl<'a> Session<'a> {
    fn new(
        rule: &'a Rule,
        member: Member<'a>,
        selection: Selection,
        new_backend: NewBackend,
        messages: Receiver<Message>,
        runner: Runner<'a>,
    ) -> Result<Self, Box<dyn Error>> {
        let mut watcher = FileWatcher::start(&selection, new_backend()?)?;
        let kind_filter = new_kind_filter(rule, &mut watcher);
        Ok(Self {
            rule,
            member,
            selection,
            messages,
            new_backend,
            watcher,
            missing_directory: None,
            debounce: Debounce::new(rule.debounce),
            loop_guard: LoopGuard::default(),
            paused_until: None,
            mode: Mode::Watching,
            run_now: false,
            is_interrupted: false,
            waits_for_turn: false,
            kind_filter,
            changed: ChangedPaths::default(),
            runner,
        })
    }

    pub fn run(mut self) -> Result<(), Box<dyn Error>> {
        let result = self.watch();
        self.runner.stop();
        if self.member.shared.shows_summary {
            self.show_summary();
        }
        result
    }

    fn watch(&mut self) -> Result<(), Box<dyn Error>> {
        if self.rule.waits_for_first_change() {
            report::info("waiting for a change");
        } else {
            self.run_now = true;
        }
        loop {
            if let Flow::Quit = self.advance()? {
                return Ok(());
            }
            match self.next_message()? {
                Some(Message::Quit) => return Ok(()),
                Some(Message::File(event)) => self.handle_event(event)?,
                Some(Message::ChildEnded) => {}
                Some(Message::RunNow) => self.run_now = true,
                Some(Message::SetMode(mode)) => self.set_mode(mode),
                Some(Message::ShowSummary) => self.show_summary(),
                None => self.check_directories()?,
            }
            self.check_command();
            self.scan_if_due();
        }
    }

    fn check_command(&mut self) {
        let was_busy = self.runner.is_busy();
        self.runner.check();
        if was_busy && !self.runner.is_busy() {
            // What the next scans find cannot come from the command then.
            self.watcher.hurry_scan();
        }
    }

    fn scan_if_due(&mut self) {
        if self.watcher.time_until_scan() == Some(Duration::ZERO)
            && let Some((change, previous_scan)) = self.watcher.scan()
        {
            self.handle_change(change, Evidence::UnchangedAt(previous_scan));
        }
    }

    fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.waits_for_turn = false;
        // A pause breaks the rhythm, so earlier runs prove nothing any more.
        self.loop_guard.reset();
    }

    fn show_summary(&self) {
        report::info(&self.runner.history().describe());
    }

    /// Waits for a message until there is something else to do.
    fn next_message(&self) -> Result<Option<Message>, RecvTimeoutError> {
        let check_interval =
            if self.runner.is_active() { RUN_POLL_INTERVAL } else { DIRECTORY_CHECK_INTERVAL };
        let timeout = match self.time_until_next_step() {
            Some(_) if self.waits_for_turn => TURN_CHECK_INTERVAL,
            Some(time) => time.min(check_interval),
            None => check_interval,
        };
        let timeout = self.watcher.time_until_scan().map_or(timeout, |time| time.min(timeout));
        match self.messages.recv_timeout(timeout) {
            Ok(message) => Ok(Some(message)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn time_until_next_step(&self) -> Option<Duration> {
        if self.run_now {
            return Some(Duration::ZERO);
        }
        if self.missing_directory.is_some() || self.mode == Mode::Paused {
            return None;
        }
        let now = Instant::now();
        match self.paused_until {
            Some(end) => Some(end.saturating_duration_since(now)),
            // The end of the command wakes the loop.
            None if self.rule.on_busy == OnBusy::Queue && self.runner.is_busy() => None,
            None => self.debounce.remaining(now),
        }
    }

    /// Takes the step that is due, if any.
    fn advance(&mut self) -> Result<Flow, Box<dyn Error>> {
        if self.rule.on_busy == OnBusy::Restart && self.member.is_in_the_way() {
            self.make_way();
        }
        let flow = match self.time_until_next_step() {
            Some(Duration::ZERO) => self.take_step()?,
            _ => Flow::Continue,
        };
        self.member.update_turn(self.turn_state());
        Ok(flow)
    }

    /// A command that never ends, such as a server, would block the earlier rules forever.
    fn make_way(&mut self) {
        report::info("an earlier rule has to run first");
        let unprocessed = self.runner.stop();
        self.changed.merge(unprocessed);
        self.is_interrupted = true;
        self.debounce.record(Instant::now());
    }

    fn turn_state(&self) -> TurnState {
        let is_held_back =
            self.missing_directory.is_some() || self.paused_until.is_some() || self.mode == Mode::Paused;
        if self.runner.is_busy() {
            TurnState::Running
        } else if self.waits_for_turn || self.run_now || (self.debounce.is_pending() && !is_held_back) {
            TurnState::Waiting
        } else {
            TurnState::Idle
        }
    }

    fn take_step(&mut self) -> Result<Flow, Box<dyn Error>> {
        self.check_directories()?;
        if self.missing_directory.is_some() && !self.run_now {
            return Ok(Flow::Continue);
        }
        self.check_command();
        self.judge_changes();
        if self.kind_filter.is_some() && self.changed.is_empty() && !self.run_now && !self.is_interrupted {
            self.loop_guard.forget_current_round();
            self.forget_next_run();
            return Ok(Flow::Continue);
        }
        if self.rule.needs_changed_files() && !self.find_files() {
            report::info("there is no changed file to give to the command, waiting for a change");
            self.changed = ChangedPaths::default();
            self.forget_next_run();
            return Ok(Flow::Continue);
        }
        if self.due_reload_signal().is_none() {
            let unprocessed = self.runner.stop();
            self.changed.merge(unprocessed);
            self.waits_for_turn = !self.member.try_take_turn();
            if self.waits_for_turn {
                return Ok(Flow::Continue);
            }
        }
        if self.paused_until.is_some() {
            return self.start_run();
        }
        if self.run_now {
            self.loop_guard.reset();
            return self.start_run();
        }
        match self.loop_guard.finish_round() {
            None => self.start_run(),
            Some(slowdown) => {
                self.pause(&slowdown);
                Ok(Flow::Continue)
            }
        }
    }

    /// Only settled changes can be judged, because a file may be gone for a moment while it is saved.
    fn judge_changes(&mut self) {
        let Some(filter) = &mut self.kind_filter else {
            return;
        };
        let files = match filter.settle(|| self.watcher.files()) {
            Judged::Files(files) => files,
            Judged::Unknown(files) => {
                self.changed.mark_incomplete();
                files
            }
        };
        if let Some(file) = files.first() {
            report::info(&format!("changed {file:?}"));
        }
        files.into_iter().for_each(|file| self.changed.add(file));
    }

    /// The user may still ask for a real restart.
    fn due_reload_signal(&self) -> Option<Signal> {
        self.rule.reload_signal.filter(|_| self.runner.is_command_at_work() && !self.run_now)
    }

    /// Makes sure that there is a file for the next run. The user may repeat the latest one.
    fn find_files(&mut self) -> bool {
        let has_files = |changed: &ChangedPaths| !changed.existing_files().is_empty();
        if has_files(&self.changed) {
            return true;
        }
        if self.run_now && has_files(self.runner.latest()) {
            self.changed.merge(self.runner.latest().clone());
            return true;
        }
        false
    }

    fn forget_next_run(&mut self) {
        self.debounce.clear();
        self.paused_until = None;
        self.run_now = false;
        self.is_interrupted = false;
        self.waits_for_turn = false;
    }

    fn pause(&mut self, slowdown: &Slowdown) {
        // A mere suspicion is not worth alarming a user who may just be saving often.
        if slowdown.certainty == Certainty::Confirmed {
            report::warning(&self.describe_loop(slowdown));
        }
        self.debounce.clear();
        self.paused_until = Some(Instant::now() + slowdown.pause);
    }

    fn describe_loop(&self, slowdown: &Slowdown) -> String {
        let (problem, advice) = match &slowdown.cause {
            Cause::SamePath(path) => {
                let pattern = suggestion::ignore_argument_for(path, self.selection.base())
                    .unwrap_or_else(|| "-i PATTERN".into());
                (format!("changes {path:?}"), pattern)
            }
            Cause::ChangingPaths(path) => (format!("changes files such as {path:?}"), "-i PATTERN".into()),
        };
        let seconds = slowdown.pause.as_secs();
        format!(
            "the command {problem} on every run, which starts it again. \
             You can ignore this with {advice}; next run in {seconds}s"
        )
    }

    fn check_directories(&mut self) -> Result<(), Box<dyn Error>> {
        if self.missing_directory.is_none()
            && let Some(directory) = self.watcher.lost_directory()
        {
            if !self.rule.wait_for_removed {
                return Err(format!("{directory:?} was removed or replaced, cannot watch it").into());
            }
            report::info(&format!("{directory:?} was removed or replaced, waiting for it to come back"));
            self.missing_directory = Some(directory.to_path_buf());
        }
        if self.missing_directory.is_some() && self.selection.exists() {
            self.watch_again()?;
        }
        Ok(())
    }

    fn watch_again(&mut self) -> Result<(), Box<dyn Error>> {
        let result = self.restart_watcher();
        if !self.selection.exists() {
            // Gone again in the meantime, so the result says nothing.
            return Ok(());
        }
        result?;
        if let Some(directory) = self.missing_directory.take() {
            report::info(&format!("{directory:?} is back"));
            self.changed.add(directory);
        }
        self.loop_guard.reset();
        self.paused_until = None;
        // The directory may still be filling up.
        self.debounce.clear();
        self.debounce.record(Instant::now());
        Ok(())
    }

    fn restart_watcher(&mut self) -> Result<(), Box<dyn Error>> {
        // The old current directory may be a deleted one with the same name.
        std::env::set_current_dir(self.selection.base())?;
        self.watcher = FileWatcher::start(&self.selection, (self.new_backend)()?)?;
        self.kind_filter = new_kind_filter(self.rule, &mut self.watcher);
        Ok(())
    }

    fn handle_event(&mut self, event: notify::Result<Event>) -> Result<(), Box<dyn Error>> {
        if let Some(change) = self.read_event(event)? {
            self.handle_change(change, Evidence::Timestamps);
        }
        Ok(())
    }

    fn handle_change(&mut self, change: Change, evidence: Evidence) {
        let Some(change) = self.keep_news(change, evidence) else {
            return;
        };
        match self.command_start_before(&change, evidence) {
            Some(start) if self.paused_until.is_none() => self.record_disturbance(&change, start),
            // The run after the pause sees it anyway.
            Some(_) if self.is_expected_during_pause(&change) => return self.absorb(&change),
            _ => {
                self.loop_guard.reset();
                self.paused_until = None;
            }
        }
        if !self.debounce.is_pending() && self.kind_filter.is_none() {
            report_change(&change);
        }
        self.debounce.record(Instant::now());
        self.collect(change);
    }

    fn read_event(&mut self, event: notify::Result<Event>) -> notify::Result<Option<Change>> {
        event.map_or_else(
            |error| {
                report::warning(&format!("watching: {error}"));
                Ok(None)
            },
            |event| self.watcher.process(&event),
        )
    }

    /// Removes what the current run has seen already, or what does not count while it is busy.
    fn keep_news(&mut self, change: Change, evidence: Evidence) -> Option<Change> {
        let drops_when_busy = self.rule.on_busy == OnBusy::Ignore;
        match change {
            Change::Unknown if drops_when_busy && self.runner.is_busy() => {
                self.kind_filter = new_kind_filter(self.rule, &mut self.watcher);
                None
            }
            Change::Unknown => Some(change),
            Change::Paths { mut reported, affected } => {
                reported.retain(|path| {
                    let is_news = !self.runner.has_seen(path, evidence)
                        && !(drops_when_busy && self.runner.was_busy_at_change_of(path, evidence));
                    if !is_news && let Some(filter) = &mut self.kind_filter {
                        filter.absorb(path);
                    }
                    is_news
                });
                (!reported.is_empty()).then_some(Change::Paths { reported, affected })
            }
        }
    }

    /// The start of the command, of this rule or another one, that may have made the change. Only a
    /// guess while a command is active, the loop guard looks for the repetition.
    fn command_start_before(&self, change: &Change, evidence: Evidence) -> Option<Instant> {
        let Change::Paths { reported, .. } = change else {
            return None;
        };
        let starts: Option<Vec<Instant>> = reported
            .iter()
            .map(|path| self.member.shared.activity.latest_start_before_change_of(path, evidence))
            .collect();
        starts?.into_iter().max()
    }

    /// While the command of another rule keeps running, only the change itself can tell the user's
    /// work from a loop.
    fn is_expected_during_pause(&self, change: &Change) -> bool {
        match change {
            Change::Paths { reported, .. } => {
                !self.member.shared.activity.is_any_active() || self.loop_guard.suspects(reported)
            }
            Change::Unknown => false,
        }
    }

    fn record_disturbance(&mut self, change: &Change, start: Instant) {
        if let Change::Paths { reported, .. } = change {
            reported.iter().for_each(|path| self.loop_guard.record(path, start.elapsed()));
        }
    }

    /// The change starts no run, but the next one of the same file is judged by it.
    fn absorb(&mut self, change: &Change) {
        if let (Some(filter), Change::Paths { reported, .. }) = (&mut self.kind_filter, change) {
            reported.iter().for_each(|path| filter.absorb(path));
        }
    }

    fn collect(&mut self, change: Change) {
        if let Some(filter) = &mut self.kind_filter {
            match change {
                Change::Paths { affected, .. } => affected.into_iter().for_each(|path| filter.note(path)),
                Change::Unknown => filter.note_unknown(),
            }
            return;
        }
        match change {
            Change::Paths { affected, .. } => affected.into_iter().for_each(|path| self.changed.add(path)),
            Change::Unknown => self.changed.mark_incomplete(),
        }
    }

    fn start_run(&mut self) -> Result<Flow, Box<dyn Error>> {
        let reload_signal = self.due_reload_signal();
        self.forget_next_run();
        self.runner.prepare_start();
        if let Flow::Quit = self.discard_seen_changes()? {
            return Ok(Flow::Quit);
        }
        self.judge_changes();
        let changed = std::mem::take(&mut self.changed);
        match reload_signal {
            Some(signal) => self.runner.reload(signal, &changed),
            None => self.runner.start(changed),
        }
        Ok(Flow::Continue)
    }

    /// Drops changes that happened before the next start, because that run sees them anyway.
    /// Without this, a command that writes a file while stopping would restart itself forever.
    fn discard_seen_changes(&mut self) -> Result<Flow, Box<dyn Error>> {
        if let Some((change, _)) = self.watcher.scan() {
            self.collect(change);
        }
        while let Ok(message) = self.messages.try_recv() {
            match message {
                Message::Quit => return Ok(Flow::Quit),
                Message::ChildEnded | Message::RunNow => {}
                Message::SetMode(mode) => self.set_mode(mode),
                Message::ShowSummary => self.show_summary(),
                Message::File(event) => {
                    if let Some(change) = self.read_event(event)? {
                        self.collect(change);
                    }
                }
            }
        }
        Ok(Flow::Continue)
    }
}

fn new_kind_filter(rule: &Rule, watcher: &mut FileWatcher) -> Option<KindFilter> {
    (!rule.change_kinds.is_empty()).then(|| KindFilter::new(&rule.change_kinds, watcher.files()))
}

fn report_change(change: &Change) {
    match change {
        Change::Paths { reported, .. } => {
            // One is enough to explain the run, the command gets the whole list.
            if let Some(path) = reported.first() {
                report::info(&format!("changed {path:?}"));
            }
        }
        Change::Unknown => report::info("too many changes at once, assuming a change"),
    }
}
