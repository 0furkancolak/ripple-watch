//! The main loop: waits for changes and replaces the running command.

use std::error::Error;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use notify::Event;
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;

use crate::cli::Config;
use crate::debounce::Debounce;
use crate::process::{Run, StopOutcome};
use crate::report;
use crate::watcher::{Change, FileWatcher};

/// How often a running command is checked for its end.
const RUN_POLL_INTERVAL: Duration = Duration::from_millis(100);
/// Shells report a process ended by signal N as 128 + N.
const SIGNAL_EXIT_BASE: u8 = 128;

enum Message {
    File(notify::Result<Event>),
    Quit(u8),
}

enum Flow {
    Continue,
    /// Leave with this exit code.
    Quit(u8),
}

struct Session<'a> {
    config: &'a Config,
    messages: Receiver<Message>,
    watcher: FileWatcher,
    debounce: Debounce,
    run: Option<Run>,
}

/// Watches until a signal arrives and returns the exit code for it.
pub fn run(config: &Config) -> Result<u8, Box<dyn Error>> {
    let (sender, messages) = mpsc::channel();
    forward_signals(sender.clone())?;
    let watcher = FileWatcher::start(&config.paths, &config.ignore_patterns, move |event| {
        // The receiver is only gone while the program is ending.
        let _ = sender.send(Message::File(event));
    })?;
    let mut session =
        Session { config, messages, watcher, debounce: Debounce::new(config.debounce), run: None };
    let result = session.watch();
    session.stop_run();
    result
}

fn forward_signals(sender: Sender<Message>) -> std::io::Result<()> {
    let mut signals = Signals::new([SIGINT, SIGTERM, SIGHUP])?;
    thread::spawn(move || {
        for signal in signals.forever() {
            let exit_code = SIGNAL_EXIT_BASE.saturating_add(signal as u8);
            if sender.send(Message::Quit(exit_code)).is_err() {
                return;
            }
        }
    });
    Ok(())
}

impl Session<'_> {
    fn watch(&mut self) -> Result<u8, Box<dyn Error>> {
        self.start_run();
        loop {
            match self.next_message()? {
                Some(Message::Quit(exit_code)) => return Ok(exit_code),
                Some(Message::File(event)) => self.handle_event(event)?,
                None => {}
            }
            self.check_run();
            let is_settled = self.debounce.remaining(Instant::now()) == Some(Duration::ZERO);
            if is_settled && let Flow::Quit(exit_code) = self.restart()? {
                return Ok(exit_code);
            }
        }
    }

    /// Blocks until a message arrives or there is something to check.
    fn next_message(&self) -> Result<Option<Message>, RecvTimeoutError> {
        let run_check = self.run.as_ref().map(|_| RUN_POLL_INTERVAL);
        let debounce_end = self.debounce.remaining(Instant::now());
        let Some(timeout) = run_check.into_iter().chain(debounce_end).min() else {
            return Ok(Some(self.messages.recv()?));
        };
        match self.messages.recv_timeout(timeout) {
            Ok(message) => Ok(Some(message)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn handle_event(&mut self, event: notify::Result<Event>) -> Result<(), Box<dyn Error>> {
        let Some(change) = self.inspect_event(event)? else {
            return Ok(());
        };
        if !self.debounce.is_pending() {
            report_change(&change);
        }
        self.debounce.record(Instant::now());
        Ok(())
    }

    fn inspect_event(&mut self, event: notify::Result<Event>) -> Result<Option<Change>, Box<dyn Error>> {
        let event = match event {
            Ok(event) => event,
            Err(error) => {
                report::warning(&format!("watching: {error}"));
                return Ok(None);
            }
        };
        if let Some(directory) = self.watcher.lost_directory(&event) {
            return Err(format!("{directory:?} was removed or replaced, cannot watch it").into());
        }
        Ok(self.watcher.relevant_change(&event))
    }

    fn restart(&mut self) -> Result<Flow, Box<dyn Error>> {
        self.stop_run();
        self.debounce.clear();
        if let Flow::Quit(exit_code) = self.discard_seen_changes()? {
            return Ok(Flow::Quit(exit_code));
        }
        self.start_run();
        Ok(Flow::Continue)
    }

    /// Drops changes that happened before the next start, because that run sees them anyway.
    /// Without this, a command that writes a file while stopping would restart itself forever.
    fn discard_seen_changes(&mut self) -> Result<Flow, Box<dyn Error>> {
        while let Ok(message) = self.messages.try_recv() {
            match message {
                Message::Quit(exit_code) => return Ok(Flow::Quit(exit_code)),
                Message::File(event) => {
                    self.inspect_event(event)?;
                }
            }
        }
        Ok(Flow::Continue)
    }

    fn start_run(&mut self) {
        let program = &self.config.program;
        report::info(&format!("running {program:?}"));
        match Run::start(program, &self.config.arguments) {
            Ok(run) => self.run = Some(run),
            // The next change may bring the program back, for example a script or a build result.
            Err(error) => report::error(&format!("cannot start {program:?}: {error}")),
        }
    }

    fn check_run(&mut self) {
        let Some(run) = &mut self.run else {
            return;
        };
        match run.take_exit_status() {
            Ok(Some(status)) => report::info(&format!("command ended: {status}")),
            Ok(None) => {}
            Err(error) => report::warning(&format!("cannot read the exit status: {error}")),
        }
        if run.is_gone() {
            self.run = None;
        }
    }

    fn stop_run(&mut self) {
        // Reports the status of a command that has just ended on its own.
        self.check_run();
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
    }
}

fn report_change(change: &Change) {
    match change {
        Change::Path(path) => report::info(&format!("changed {path:?}")),
        Change::Unknown => report::info("too many changes at once, assuming a change"),
    }
}
