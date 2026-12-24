//! Status lines go to stderr so the command's stdout stays clean.

use std::io::Write;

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
    // `eprintln!` panics once the terminal is gone, which would skip the graceful shutdown.
    let _ = writeln!(std::io::stderr(), "[ripple-watch] {message}");
}
