//! Signals that can be chosen by name.

use std::ffi::c_int;
use std::fmt;

#[cfg(test)]
mod tests;

/// Only signals that programs commonly use for stopping or reloading.
#[cfg(unix)]
const SIGNALS: [Signal; 8] = [
    Signal { name: "HUP", number: libc::SIGHUP },
    Signal { name: "INT", number: libc::SIGINT },
    Signal { name: "QUIT", number: libc::SIGQUIT },
    Signal::KILL,
    Signal { name: "USR1", number: libc::SIGUSR1 },
    Signal { name: "USR2", number: libc::SIGUSR2 },
    Signal::TERM,
    Signal { name: "WINCH", number: libc::SIGWINCH },
];

/// Windows only knows Ctrl+Break, which stands for TERM here, and killing.
#[cfg(windows)]
const SIGNALS: [Signal; 2] = [Signal::KILL, Signal::TERM];

pub const NAMES: [&str; SIGNALS.len()] = {
    let mut names = [""; SIGNALS.len()];
    let mut index = 0;
    while index < names.len() {
        names[index] = SIGNALS[index].name;
        index += 1;
    }
    names
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Signal {
    name: &'static str,
    #[cfg_attr(all(windows, not(test)), expect(dead_code, reason = "Windows has no signal numbers"))]
    pub number: c_int,
}

impl Signal {
    // POSIX fixes these two numbers.
    pub const KILL: Self = Self { name: "KILL", number: 9 };
    pub const TERM: Self = Self { name: "TERM", number: 15 };

    /// With or without the prefix `SIG`, in any case.
    pub fn parse(text: &str) -> Result<Self, String> {
        let upper = text.to_ascii_uppercase();
        let name = upper.strip_prefix("SIG").unwrap_or(&upper);
        SIGNALS
            .into_iter()
            .find(|signal| signal.name == name)
            .ok_or_else(|| format!("{text:?} is not one of {}", NAMES.join(", ")))
    }
}

impl fmt::Display for Signal {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "SIG{}", self.name)
    }
}
