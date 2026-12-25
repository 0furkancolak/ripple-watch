//! Reads and changes the state of the terminal.

use std::io::{self, IsTerminal, Write};
use std::mem::MaybeUninit;

use libc::termios;

/// Clears the screen and the scrollback and moves to the top left corner.
const CLEAR: &str = "\x1b[2J\x1b[3J\x1b[H";

pub fn clear() {
    let mut stdout = io::stdout();
    if stdout.is_terminal() {
        // Not worth stopping for, the run itself matters more.
        let _ = stdout.write_all(CLEAR.as_bytes()).and_then(|()| stdout.flush());
    }
}

/// The answer of `tcgetpgrp` when it fails.
const NO_GROUP: libc::pid_t = -1;

/// How the terminal of the standard input treats what is typed.
#[derive(Clone, Copy)]
pub struct InputMode(termios);

impl InputMode {
    pub fn current() -> io::Result<Self> {
        let mut mode = MaybeUninit::uninit();
        // SAFETY: tcgetattr fills in the whole structure if it succeeds.
        unsafe {
            match libc::tcgetattr(libc::STDIN_FILENO, mode.as_mut_ptr()) {
                0 => Ok(Self(mode.assume_init())),
                _ => Err(io::Error::last_os_error()),
            }
        }
    }

    /// Delivers every key at once and does not show it. Ctrl-C and the like still work.
    pub fn with_single_keys(mut self) -> Self {
        self.0.c_lflag &= !(libc::ICANON | libc::ECHO);
        self.0.c_cc[libc::VMIN] = 1;
        self.0.c_cc[libc::VTIME] = 0;
        self
    }

    pub fn has_single_keys(&self) -> bool {
        self.0.c_lflag & (libc::ICANON | libc::ECHO) == 0
    }

    pub fn apply(&self) -> io::Result<()> {
        // SAFETY: tcsetattr only reads the structure.
        match unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &self.0) } {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }
}

/// False while a shell has put the program into the background, where the terminal is not its own.
pub fn is_in_foreground() -> bool {
    // SAFETY: both functions take plain integers or nothing.
    let (owner, own_group) = unsafe { (libc::tcgetpgrp(libc::STDIN_FILENO), libc::getpgrp()) };
    // No shell takes part if the terminal does not control this session.
    owner == own_group || owner == NO_GROUP
}
