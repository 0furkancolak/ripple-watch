//! The main loop: waits for changes and replaces the running command.

use std::error::Error;
use std::ffi::OsStr;
use std::iter;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use notify::Event;
use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM};
use signal_hook::iterator::Signals;

use crate::cli::Config;
use crate::debounce::Debounce;
use crate::process::{Run, StopOutcome};
use crate::report;
use crate::start_mark::StartMark;
use crate::watcher::{Change, FileWatcher};

/// How often a running command is checked for its end.
const RUN_POLL_INTERVAL: Duration = Duration::from_millis(100);
/// How often the watched directories are checked for having been moved away.
const DIRECTORY_CHECK_INTERVAL: Duration = Duration::from_secs(1);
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
    start_mark: StartMark,
    run: Option<Run>,
}

/// Watches until a signal arrives and returns the exit code for it.
pub fn run(config: &Config) -> Result<u8, Box<dyn Error>> {
    let (sender, messages) = mpsc::channel();
    forward_signals(sender.clone())?;
    let watcher = FileWatcher::start(&config.paths, &config.all_ignore_patterns(), move |event| {
        // The receiver is only gone while the program is ending.
        let _ = sender.send(Message::File(event));
    })?;
    let mut session = Session {
        config,
        messages,
        watcher,
        debounce: Debounce::new(config.debounce),
        start_mark: StartMark::place(),
        run: None,
    };
    let result = session.watch();
    session.stop_run();
    result
}

fn forward_signals(sender: Sender<Message>) -> std::io::Result<()> {
    let mut signals = Signals::new([SIGINT, SIGQUIT, SIGTERM, SIGHUP])?;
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
        if let Flow::Quit(exit_code) = self.restart()? {
            return Ok(exit_code);
        }
        loop {
            match self.next_message()? {
                Some(Message::Quit(exit_code)) => return Ok(exit_code),
                Some(Message::File(event)) => self.handle_event(event)?,
                None => self.check_directories()?,
            }
            self.check_run();
            let is_settled = self.debounce.remaining(Instant::now()) == Some(Duration::ZERO);
            if is_settled && let Flow::Quit(exit_code) = self.restart()? {
                return Ok(exit_code);
            }
        }
    }

    /// Waits for a message until there is something else to check.
    fn next_message(&self) -> Result<Option<Message>, RecvTimeoutError> {
        let check_interval = match self.run {
            Some(_) => RUN_POLL_INTERVAL,
            None => DIRECTORY_CHECK_INTERVAL,
        };
        let debounce_end = self.debounce.remaining(Instant::now());
        let timeout = debounce_end.map_or(check_interval, |end| end.min(check_interval));
        match self.messages.recv_timeout(timeout) {
            Ok(message) => Ok(Some(message)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(error) => Err(error),
        }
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
        if !self.debounce.is_pending() {
            report_change(&change);
        }
        self.debounce.record(Instant::now());
        Ok(())
    }

    fn inspect_event(&mut self, event: notify::Result<Event>) -> notify::Result<Option<Change>> {
        let change = match event {
            Ok(event) => self.watcher.process(&event)?,
            Err(error) => {
                report::warning(&format!("watching: {error}"));
                None
            }
        };
        Ok(change.filter(|change| !self.is_known_to_current_run(change)))
    }

    fn is_known_to_current_run(&self, change: &Change) -> bool {
        match change {
            Change::Path(path) => self.start_mark.is_later_than_change_of(path),
            Change::Unknown => false,
        }
    }

    fn restart(&mut self) -> Result<Flow, Box<dyn Error>> {
        self.check_directories()?;
        self.stop_run();
        self.debounce.clear();
        self.start_mark = StartMark::place();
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
        report::info(&format!("running {}", describe_command(self.config)));
        match Run::start(program, &self.config.arguments) {
            Ok(run) => self.run = Some(run),
            // The next change may bring the program back, for example a script or a build result.
            Err(error) => report::error(&format!("cannot start {program:?}: {error}; waiting for a change")),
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

/// Quotes only what would be ambiguous or unsafe to print as it is.
fn describe_command(config: &Config) -> String {
    let words = iter::once(&config.program).chain(&config.arguments);
    words.map(|word| describe_word(word)).collect::<Vec<_>>().join(" ")
}

fn describe_word(word: &OsStr) -> String {
    let is_plain = |character: char| character.is_alphanumeric() || "-_=+./,:@%".contains(character);
    match word.to_str() {
        Some(text) if !text.is_empty() && text.chars().all(is_plain) => text.to_string(),
        _ => format!("{word:?}"),
    }
}

fn report_change(change: &Change) {
    match change {
        Change::Path(path) => report::info(&format!("changed {path:?}")),
        Change::Unknown => report::info("too many changes at once, assuming a change"),
    }
}
