//! The main loop: waits for changes and decides when the command runs again.

use std::error::Error;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use notify::{Event, Watcher};
use signal_hook::consts::{SIGCHLD, SIGHUP, SIGINT, SIGQUIT, SIGTERM};
use signal_hook::iterator::Signals;

use crate::changed_paths::ChangedPaths;
use crate::cli::{Config, OnBusy};
use crate::debounce::Debounce;
use crate::keyboard;
use crate::loop_guard::{Cause, Certainty, LoopGuard, Slowdown};
use crate::report;
use crate::runner::Runner;
use crate::suggestion;
use crate::watcher::{self, Change, FileWatcher, Selection};

#[cfg(test)]
mod tests;

/// How often a running command is checked, for background processes that end without a signal.
const RUN_POLL_INTERVAL: Duration = Duration::from_millis(100);
/// How often the watched directories are checked for having been moved away.
const DIRECTORY_CHECK_INTERVAL: Duration = Duration::from_secs(1);
/// Later events are always trusted, so that a file server with a slow clock does no lasting harm.
const LATE_EVENT_WINDOW: Duration = Duration::from_secs(2);
/// Shells report a process ended by signal N as 128 + N.
const SIGNAL_EXIT_BASE: u8 = 128;

enum Message {
    File(notify::Result<Event>),
    /// Only wakes the loop, which then looks at the command.
    ChildEnded,
    /// The user asked for a run.
    RunNow,
    Quit(u8),
}

enum Flow {
    Continue,
    /// Leave with this exit code.
    Quit(u8),
}

/// Connects a new watcher to `Session::messages`.
type NewBackend = Box<dyn Fn() -> notify::Result<Box<dyn Watcher>>>;

struct Session<'a> {
    config: &'a Config,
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
    run_now: bool,
    /// What changed since the latest start.
    changed: ChangedPaths,
    runner: Runner<'a>,
}

/// Watches until a signal arrives and returns the exit code for it.
pub fn run(config: &Config) -> Result<u8, Box<dyn Error>> {
    let (sender, messages) = mpsc::channel();
    forward_signals(sender.clone())?;
    let selection = Selection::new(config)?;
    let keyboard_sender = sender.clone();
    let new_backend = move || {
        let sender = sender.clone();
        watcher::native_backend(move |event| {
            // The receiver is only gone while the program is ending.
            let _ = sender.send(Message::File(event));
        })
    };
    let session = Session::new(config, selection, Box::new(new_backend), messages, LATE_EVENT_WINDOW)?;
    if keyboard::is_available() {
        keyboard::listen(move || keyboard_sender.send(Message::RunNow).is_ok());
        report::info("press Enter to run again");
    }
    session.run()
}

fn forward_signals(sender: Sender<Message>) -> std::io::Result<()> {
    let mut signals = Signals::new([SIGCHLD, SIGINT, SIGQUIT, SIGTERM, SIGHUP])?;
    thread::spawn(move || {
        for signal in signals.forever() {
            let message = match signal {
                SIGCHLD => Message::ChildEnded,
                _ => Message::Quit(SIGNAL_EXIT_BASE.saturating_add(signal as u8)),
            };
            if sender.send(message).is_err() {
                return;
            }
        }
    });
    Ok(())
}

impl<'a> Session<'a> {
    fn new(
        config: &'a Config,
        selection: Selection,
        new_backend: NewBackend,
        messages: Receiver<Message>,
        late_event_window: Duration,
    ) -> Result<Self, Box<dyn Error>> {
        let watcher = FileWatcher::start(&selection, new_backend()?)?;
        Ok(Self {
            config,
            selection,
            messages,
            new_backend,
            watcher,
            missing_directory: None,
            debounce: Debounce::new(config.debounce),
            loop_guard: LoopGuard::default(),
            paused_until: None,
            run_now: false,
            changed: ChangedPaths::default(),
            runner: Runner::new(config, late_event_window),
        })
    }

    fn run(mut self) -> Result<u8, Box<dyn Error>> {
        let result = self.watch();
        self.runner.stop();
        result
    }

    fn watch(&mut self) -> Result<u8, Box<dyn Error>> {
        let mut flow = self.start_first_run()?;
        loop {
            if let Flow::Quit(exit_code) = flow {
                return Ok(exit_code);
            }
            match self.next_message()? {
                Some(Message::Quit(exit_code)) => return Ok(exit_code),
                Some(Message::File(event)) => self.handle_event(event)?,
                Some(Message::ChildEnded) => {}
                Some(Message::RunNow) => self.run_now = true,
                None => self.check_directories()?,
            }
            self.runner.check();
            flow = self.advance()?;
        }
    }

    fn start_first_run(&mut self) -> Result<Flow, Box<dyn Error>> {
        if self.config.postpone {
            report::info("waiting for a change");
            return Ok(Flow::Continue);
        }
        self.start_run()
    }

    /// Waits for a message until there is something else to do.
    fn next_message(&self) -> Result<Option<Message>, RecvTimeoutError> {
        let check_interval =
            if self.runner.is_active() { RUN_POLL_INTERVAL } else { DIRECTORY_CHECK_INTERVAL };
        let timeout = self.time_until_next_step().map_or(check_interval, |time| time.min(check_interval));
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
        if self.missing_directory.is_some() {
            return None;
        }
        let now = Instant::now();
        match self.paused_until {
            Some(end) => Some(end.saturating_duration_since(now)),
            // The end of the command wakes the loop.
            None if self.config.on_busy == OnBusy::Queue && self.runner.is_busy() => None,
            None => self.debounce.remaining(now),
        }
    }

    /// Takes the step that is due, if any.
    fn advance(&mut self) -> Result<Flow, Box<dyn Error>> {
        if self.time_until_next_step() != Some(Duration::ZERO) {
            return Ok(Flow::Continue);
        }
        self.check_directories()?;
        if self.missing_directory.is_some() && !self.run_now {
            return Ok(Flow::Continue);
        }
        if self.paused_until.is_some() {
            return self.start_run();
        }
        let unprocessed = self.runner.stop();
        self.changed.merge(unprocessed);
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
            if !self.config.wait_for_removed {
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
        Ok(())
    }

    fn handle_event(&mut self, event: notify::Result<Event>) -> Result<(), Box<dyn Error>> {
        let Some(change) = self.read_event(event)?.and_then(|change| self.keep_news(change)) else {
            return Ok(());
        };
        if self.is_made_by_command(&change) {
            if self.paused_until.is_some() {
                // The run after the pause sees it anyway.
                return Ok(());
            }
            self.record_disturbance(&change);
        } else {
            self.loop_guard.reset();
            self.paused_until = None;
        }
        if !self.debounce.is_pending() {
            report_change(&change);
        }
        self.debounce.record(Instant::now());
        self.collect(change);
        Ok(())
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
    fn keep_news(&self, change: Change) -> Option<Change> {
        let drops_when_busy = self.config.on_busy == OnBusy::Ignore;
        match change {
            Change::Unknown if drops_when_busy && self.runner.is_busy() => None,
            Change::Unknown => Some(change),
            Change::Paths { mut reported, affected } => {
                reported.retain(|path| {
                    !self.runner.has_seen(path)
                        && !(drops_when_busy && self.runner.was_busy_at_change_of(path))
                });
                (!reported.is_empty()).then_some(Change::Paths { reported, affected })
            }
        }
    }

    /// Only a guess while the command is active, the loop guard looks for the repetition.
    fn is_made_by_command(&self, change: &Change) -> bool {
        match change {
            Change::Paths { reported, .. } => {
                reported.iter().all(|path| self.runner.was_active_at_change_of(path))
            }
            Change::Unknown => false,
        }
    }

    fn record_disturbance(&mut self, change: &Change) {
        if let Change::Paths { reported, .. } = change {
            let time = self.runner.time_since_start();
            reported.iter().for_each(|path| self.loop_guard.record(path, time));
        }
    }

    fn collect(&mut self, change: Change) {
        match change {
            Change::Paths { affected, .. } => affected.into_iter().for_each(|path| self.changed.add(path)),
            Change::Unknown => self.changed.mark_incomplete(),
        }
    }

    fn start_run(&mut self) -> Result<Flow, Box<dyn Error>> {
        self.debounce.clear();
        self.paused_until = None;
        self.run_now = false;
        self.runner.prepare_start();
        if let Flow::Quit(exit_code) = self.discard_seen_changes()? {
            return Ok(Flow::Quit(exit_code));
        }
        self.runner.start(std::mem::take(&mut self.changed));
        Ok(Flow::Continue)
    }

    /// Drops changes that happened before the next start, because that run sees them anyway.
    /// Without this, a command that writes a file while stopping would restart itself forever.
    fn discard_seen_changes(&mut self) -> Result<Flow, Box<dyn Error>> {
        while let Ok(message) = self.messages.try_recv() {
            match message {
                Message::Quit(exit_code) => return Ok(Flow::Quit(exit_code)),
                Message::ChildEnded | Message::RunNow => {}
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
