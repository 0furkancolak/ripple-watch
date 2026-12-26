//! Listens for single keys when the program is used in a terminal.
//!
//! The command has an empty stdin of its own, so nothing is taken from it.

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::listen;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::listen;

pub const HELP: &str = "\
keys:
  Enter  run again
  p      pause, and go on
  s      show the latest runs
  c      clear the terminal
  q      quit
  h      show this help";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    RunNow,
    TogglePause,
    ShowSummary,
    Clear,
    Quit,
    ShowHelp,
}

impl Key {
    fn from_byte(byte: u8) -> Option<Self> {
        match byte.to_ascii_lowercase() {
            b'\n' | b'\r' => Some(Self::RunNow),
            b'p' => Some(Self::TogglePause),
            b's' => Some(Self::ShowSummary),
            b'c' => Some(Self::Clear),
            b'q' => Some(Self::Quit),
            b'h' | b'?' => Some(Self::ShowHelp),
            _ => None,
        }
    }
}
