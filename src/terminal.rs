//! Reads and changes the state of the terminal.

use std::io::{self, IsTerminal, Write};

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::{InputMode, is_in_foreground};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{InputMode, allow_escape_sequences};

/// Clears the screen and the scrollback and moves to the top left corner.
const CLEAR: &str = "\x1b[2J\x1b[3J\x1b[H";

pub fn clear() {
    let mut stdout = io::stdout();
    if stdout.is_terminal() {
        // Not worth stopping for, the run itself matters more.
        let _ = stdout.write_all(CLEAR.as_bytes()).and_then(|()| stdout.flush());
    }
}
