//! The main loop: waits for changes and decides when the command runs again.

use std::error::Error;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use notify::Event;
use signal_hook::consts::{SIGCHLD, SIGHUP, SIGINT, SIGQUIT, SIGTERM};
use signal_hook::iterator::Signals;

use crate::cli::{Config, OnBusy};
use crate::debounce::Debounce;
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
    Quit(u8),
}

enum Flow {
    Continue,
    /// Leave with this exit code.
    Quit(u8),
}

struct Session<'a> {
    config: &'a Config,
    selection: Selection,
    messages: Receiver<Message>,
    watcher: FileWatcher,
    debounce: Debounce,
    loop_guard: LoopGuard,
    /// Set while the next run is held back because of a suspected loop.
    paused_until: Option<Instant>,
    runner: Runner<'a>,
}

/// Watches until a signal arrives and returns the exit code for it.
pub fn run(config: &Config) -> Result<u8, Box<dyn Error>> {
    let (sender, messages) = mpsc::channel();
    forward_signals(sender.clone())?;
    let selection = Selection::new(config)?;
    let backend = watcher::native_backend(move |event| {
        // The receiver is only gone while the program is ending.
        let _ = sender.send(Message::File(event));
    })?;
    let watcher = FileWatcher::start(&selection, backend)?;
    Session::new(config, selection, messages, watcher, LATE_EVENT_WINDOW).run()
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
        messages: Receiver<Message>,
        watcher: FileWatcher,
        late_event_window: Duration,
    ) -> Self {
        Self {
            config,
            selection,
            messages,
            watcher,
            debounce: Debounce::new(config.debounce),
            loop_guard: LoopGuard::default(),
            paused_until: None,
            runner: Runner::new(config, late_event_window),
        }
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
        if self.paused_until.is_some() {
            return self.start_run();
        }
        self.runner.stop();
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

    fn check_directories(&self) -> Result<(), String> {
        match self.watcher.lost_directory() {
            Some(directory) => Err(format!("{directory:?} was removed or replaced, cannot watch it")),
            None => Ok(()),
        }
    }

    fn handle_event(&mut self, event: notify::Result<Event>) -> Result<(), Box<dyn Error>> {
        let Some(change) = self.inspect_event(event)? else {
            return Ok(());
        };
        if self.config.on_busy == OnBusy::Ignore && self.happened_while_busy(&change) {
            return Ok(());
        }
        let changed_by_command = match &change {
            Change::Path(path) => self.runner.was_active_at_change_of(path).then(|| path.clone()),
            Change::Unknown => None,
        };
        match changed_by_command {
            // The run after the pause sees it anyway.
            Some(_) if self.paused_until.is_some() => return Ok(()),
            Some(path) => self.record_disturbance(path),
            None => {
                self.loop_guard.reset();
                self.paused_until = None;
            }
        }
        if !self.debounce.is_pending() {
            report_change(&change);
        }
        self.debounce.record(Instant::now());
        Ok(())
    }

    fn happened_while_busy(&self, change: &Change) -> bool {
        match change {
            Change::Path(path) => self.runner.was_busy_at_change_of(path),
            Change::Unknown => self.runner.is_busy(),
        }
    }

    fn record_disturbance(&mut self, path: PathBuf) {
        self.loop_guard.record(&path, self.runner.time_since_start());
    }

    fn inspect_event(&mut self, event: notify::Result<Event>) -> notify::Result<Option<Change>> {
        let change = match event {
            Ok(event) => self.watcher.process(&event)?,
            Err(error) => {
                report::warning(&format!("watching: {error}"));
                None
            }
        };
        Ok(change.filter(|change| match change {
            Change::Path(path) => !self.runner.has_seen(path),
            Change::Unknown => true,
        }))
    }

    fn start_run(&mut self) -> Result<Flow, Box<dyn Error>> {
        self.debounce.clear();
        self.paused_until = None;
        self.runner.prepare_start();
        if let Flow::Quit(exit_code) = self.discard_seen_changes()? {
            return Ok(Flow::Quit(exit_code));
        }
        self.runner.start();
        Ok(Flow::Continue)
    }

    /// Drops changes that happened before the next start, because that run sees them anyway.
    /// Without this, a command that writes a file while stopping would restart itself forever.
    fn discard_seen_changes(&mut self) -> Result<Flow, Box<dyn Error>> {
        while let Ok(message) = self.messages.try_recv() {
            match message {
                Message::Quit(exit_code) => return Ok(Flow::Quit(exit_code)),
                Message::ChildEnded => {}
                Message::File(event) => {
                    self.inspect_event(event)?;
                }
            }
        }
        Ok(Flow::Continue)
    }
}

fn report_change(change: &Change) {
    match change {
        Change::Path(path) => report::info(&format!("changed {path:?}")),
        Change::Unknown => report::info("too many changes at once, assuming a change"),
    }
}
