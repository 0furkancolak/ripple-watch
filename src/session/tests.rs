//! Drives the session with a source of events that reports late, as FSEvents on macOS may do.

use std::fs;
use std::path::{Path, PathBuf};

use notify::{NullWatcher, RecommendedWatcher, RecursiveMode, Watcher};
use tempfile::TempDir;

use super::*;
use crate::cli::{self, Request};
use crate::resolved_path;
use crate::rule::Plan;
use crate::shared::Shared;
use std::thread;

/// Shorter than the delay, so that every report counts as a new change.
const WINDOW: Duration = Duration::from_millis(100);
const DELAY: Duration = Duration::from_millis(400);

/// A loop shows in its steady rhythm, and the `sh` of Git starts too unevenly for that.
#[cfg(windows)]
const SHELL: [&str; 2] = ["cmd", "/c"];
#[cfg(unix)]
const SHELL: [&str; 2] = ["sh", "-c"];

struct LateReports {
    watched: TempDir,
    outside: TempDir,
}

impl LateReports {
    fn new() -> Self {
        Self { watched: tempfile::tempdir().unwrap(), outside: tempfile::tempdir().unwrap() }
    }

    fn log(&self) -> PathBuf {
        self.outside.path().join("log")
    }

    fn runs(&self) -> usize {
        fs::read_to_string(self.log()).unwrap_or_default().lines().count()
    }

    /// Watches for `duration` while `script` runs on every change and `user` does its part.
    fn watch(&self, script: &str, duration: Duration, user: impl FnOnce(&Path) + Send) {
        let script = script.replace("$LOG", self.log().to_str().unwrap());
        let plan = self.plan(&script);
        let rule = &plan.rules[0];
        let shared = Shared::new(&plan).unwrap();
        let member = Member { index: 0, shared: &shared };
        let (sender, messages) = mpsc::channel();
        let selection = Selection::new(rule).unwrap();
        let new_backend: NewBackend = Box::new(|| Ok(Box::new(NullWatcher)));
        let runner = Runner::new(rule, member, Style::Direct, WINDOW);
        let session = Session::new(rule, member, selection, new_backend, messages, runner).unwrap();
        let _source = report_late(self.watched.path(), sender.clone());
        thread::scope(|scope| {
            scope.spawn(|| user(self.watched.path()));
            scope.spawn(move || {
                thread::sleep(duration);
                sender.send(Message::Quit).unwrap();
            });
            session.run().unwrap();
        });
    }

    fn plan(&self, script: &str) -> Plan {
        let directory = self.watched.path().to_str().unwrap();
        let [shell, option] = SHELL;
        let words = ["--debounce", "20", "-w", directory, shell, option, script];
        match cli::parse(words.map(Into::into)) {
            Ok(Request::Watch(plan)) => plan,
            other => panic!("unexpected {other:?}"),
        }
    }
}

fn report_late(directory: &Path, sender: Sender<Message>) -> RecommendedWatcher {
    // The reports name the directory as it is given here, and the session knows its resolved name.
    let directory = resolved_path::resolve(directory).unwrap();
    let (delayed, events) = mpsc::channel::<(Instant, notify::Result<Event>)>();
    thread::spawn(move || {
        for (due, event) in events {
            thread::sleep(due.saturating_duration_since(Instant::now()));
            let _ = sender.send(Message::File(event));
        }
    });
    let mut source = notify::recommended_watcher(move |event| {
        let _ = delayed.send((Instant::now() + DELAY, event));
    })
    .unwrap();
    source.watch(&directory, RecursiveMode::Recursive).unwrap();
    source
}

#[test]
fn a_loop_through_late_reports_is_slowed_down() {
    let fixture = LateReports::new();
    let state = fixture.watched.path().join("state");
    #[cfg(unix)]
    let script = format!("echo run >> $LOG; date +%N > '{}'", state.display());
    #[cfg(windows)]
    let script = format!("echo run>>$LOG& echo %TIME%>{}", state.display());
    fixture.watch(&script, Duration::from_secs(12), |_| {});

    // Without a slowdown there would be about 26. Usually there are ten, and a few more when a busy
    // machine delays one run, because the guard then waits for a steady rhythm again.
    let runs = fixture.runs();
    assert!((5..=15).contains(&runs), "{runs} runs");
}

#[test]
fn a_late_report_of_a_user_change_still_starts_a_run() {
    let fixture = LateReports::new();
    fixture.watch("echo run >> $LOG", Duration::from_secs(2), |directory| {
        thread::sleep(Duration::from_millis(500));
        fs::write(directory.join("a.txt"), "").unwrap();
    });
    assert_eq!(fixture.runs(), 2);
}
