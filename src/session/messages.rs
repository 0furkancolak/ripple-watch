//! The longer texts of a session.

use std::path::Path;

use crate::loop_guard::{Cause, Slowdown};
use crate::report;
use crate::rule::Rule;
use crate::suggestion::{self, Destination};
use crate::watcher::Change;

pub fn describe_loop(slowdown: &Slowdown, rule: &Rule, base: &Path) -> String {
    let destination = if rule.name.is_some() { Destination::File } else { Destination::CommandLine };
    let (problem, path) = match &slowdown.cause {
        Cause::SamePath(path) => (format!("changes {path:?}"), Some(path)),
        Cause::ChangingPaths(path) => (format!("changes files such as {path:?}"), None),
    };
    let advice = path
        .and_then(|path| suggestion::ignore_setting_for(path, base, destination))
        .unwrap_or_else(|| suggestion::example(destination).into());
    let seconds = slowdown.pause.as_secs();
    format!(
        "the command {problem} on every run, which starts it again. \
         You can ignore this with {advice}; next run in {seconds}s"
    )
}

pub fn report_change(change: &Change) {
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
