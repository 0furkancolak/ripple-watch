//! Status lines go to stderr so the command's stdout stays clean.

use std::cell::RefCell;
use std::io::Write;

use crate::label::Label;

thread_local! {
    /// Every rule has a thread of its own.
    static LABEL: RefCell<Option<Label>> = const { RefCell::new(None) };
}

/// Puts the label in front of everything that this thread reports from now on.
pub fn set_label(label: Option<Label>) {
    LABEL.set(label);
}

pub fn info(message: &str) {
    write_line(message);
}

pub fn warning(message: &str) {
    write_line(&format!("warning: {message}"));
}

pub fn error(message: &str) {
    write_line(&format!("error: {message}"));
}

fn write_line(message: &str) {
    let stderr = std::io::stderr();
    let label = LABEL.with_borrow(|label| label.as_ref().map(|label| label.text_for(&stderr) + ": "));
    // One write per line keeps the lines of several rules apart.
    let line = format!("[ripple-watch] {}{message}\n", label.unwrap_or_default());
    // `eprintln!` panics once the terminal is gone, which would skip the graceful shutdown.
    let _ = stderr.lock().write_all(line.as_bytes());
}
