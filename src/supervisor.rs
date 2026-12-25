//! Runs every rule in a thread of its own and passes on what concerns all of them.

use std::error::Error;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use signal_hook::consts::{SIGCHLD, SIGHUP, SIGINT, SIGQUIT, SIGTERM};
use signal_hook::iterator::Signals;

use crate::keyboard::{self, Key};
use crate::label::Label;
use crate::output::Style;
use crate::report;
use crate::rule::{Order, Plan, Rule};
use crate::session::{self, Message, Mode, Session};
use crate::shared::{Member, Shared};
use crate::terminal;

/// Shells report a process ended by signal N as 128 + N.
const SIGNAL_EXIT_BASE: u8 = 128;
const EXIT_SUCCESS: u8 = 0;
const EXIT_FAILURE: u8 = 1;

enum Notice {
    ChildEnded,
    Key(Key),
    Quit(u8),
    /// One of the rules cannot go on.
    SessionEnded,
}

/// Tells the supervisor about the end of a session, even if that is a panic.
struct EndNotice(Sender<Notice>);

impl Drop for EndNotice {
    fn drop(&mut self) {
        // The receiver is only gone while the program is ending.
        let _ = self.0.send(Notice::SessionEnded);
    }
}

/// Watches until a signal arrives or a rule fails and returns the exit code.
pub fn run(plan: &Plan) -> Result<u8, Box<dyn Error>> {
    let (sender, notices) = mpsc::channel();
    forward_signals(sender.clone())?;
    let shared = Shared::new(plan)?;
    let mut inboxes = Vec::new();
    let mut sessions = Vec::new();
    for (index, rule) in plan.rules.iter().enumerate() {
        let label = rule.name.as_deref().map(|name| Label::new(name, index));
        report::set_label(label.clone());
        let member = Member { index, shared: &shared };
        let (inbox, session) = session::open(rule, member, style_of(plan, label.as_ref()))
            .map_err(|error| describe_failure(rule, &*error))?;
        inboxes.push(inbox);
        sessions.push((label, session));
    }
    report::set_label(None);
    let key_sender = sender.clone();
    // Gives the terminal back at the end of this function.
    let keyboard = keyboard::listen(move |key| key_sender.send(Notice::Key(key)).is_ok())?;
    if keyboard.is_some() {
        report::info("press Enter to run again, h for help");
    }
    Ok(run_sessions(sessions, &inboxes, &sender, &notices))
}

fn describe_failure(rule: &Rule, error: &dyn Error) -> String {
    match &rule.name {
        Some(name) => format!("{name}: {error}"),
        None => error.to_string(),
    }
}

/// Output only needs a name if several commands write at the same time.
fn style_of(plan: &Plan, label: Option<&Label>) -> Style {
    match label {
        Some(label) if plan.order == Order::Parallel && plan.rules.len() > 1 => {
            Style::Labelled(label.clone())
        }
        _ => Style::Direct,
    }
}

fn run_sessions(
    sessions: Vec<(Option<Label>, Session)>,
    inboxes: &[Sender<Message>],
    sender: &Sender<Notice>,
    notices: &Receiver<Notice>,
) -> u8 {
    // The scope waits for all sessions, which stop their commands at the same time.
    thread::scope(|scope| {
        for (label, session) in sessions {
            let end_notice = EndNotice(sender.clone());
            scope.spawn(move || {
                let _end_notice = end_notice;
                report::set_label(label);
                if let Err(error) = session.run() {
                    report::error(&error.to_string());
                }
            });
        }
        let exit_code = supervise(inboxes, notices);
        broadcast(inboxes, || Message::Quit);
        exit_code
    })
}

fn supervise(inboxes: &[Sender<Message>], notices: &Receiver<Notice>) -> u8 {
    let mut mode = Mode::Watching;
    for notice in notices {
        match notice {
            Notice::ChildEnded => broadcast(inboxes, || Message::ChildEnded),
            Notice::Key(Key::RunNow) => broadcast(inboxes, || Message::RunNow),
            Notice::Key(Key::TogglePause) => {
                mode = toggle(mode);
                broadcast(inboxes, || Message::SetMode(mode));
            }
            Notice::Key(Key::ShowSummary) => broadcast(inboxes, || Message::ShowSummary),
            Notice::Key(Key::Clear) => terminal::clear(),
            Notice::Key(Key::ShowHelp) => report::info(keyboard::HELP),
            Notice::Key(Key::Quit) => return EXIT_SUCCESS,
            Notice::Quit(exit_code) => return exit_code,
            Notice::SessionEnded => return EXIT_FAILURE,
        }
    }
    EXIT_FAILURE
}

fn toggle(mode: Mode) -> Mode {
    match mode {
        Mode::Watching => {
            report::info("paused, changes wait until you press p again");
            Mode::Paused
        }
        Mode::Paused => {
            report::info("watching again");
            Mode::Watching
        }
    }
}

fn broadcast(inboxes: &[Sender<Message>], message: impl Fn() -> Message) {
    for inbox in inboxes {
        // A session that has ended reports that itself.
        let _ = inbox.send(message());
    }
}

fn forward_signals(sender: Sender<Notice>) -> std::io::Result<()> {
    let mut signals = Signals::new([SIGCHLD, SIGINT, SIGQUIT, SIGTERM, SIGHUP])?;
    thread::spawn(move || {
        for signal in signals.forever() {
            let notice = match signal {
                SIGCHLD => Notice::ChildEnded,
                _ => Notice::Quit(SIGNAL_EXIT_BASE.saturating_add(signal as u8)),
            };
            if sender.send(notice).is_err() {
                return;
            }
        }
    });
    Ok(())
}
