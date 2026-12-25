//! Signals that can be chosen by name.

use std::fmt;

use libc::c_int;

#[cfg(test)]
mod tests;

/// Only signals that programs commonly use for stopping or reloading.
const SIGNALS: [Signal; 8] = [
    Signal { name: "HUP", number: libc::SIGHUP },
    Signal { name: "INT", number: libc::SIGINT },
    Signal { name: "QUIT", number: libc::SIGQUIT },
    Signal { name: "KILL", number: libc::SIGKILL },
    Signal { name: "USR1", number: libc::SIGUSR1 },
    Signal { name: "USR2", number: libc::SIGUSR2 },
    Signal { name: "TERM", number: libc::SIGTERM },
    Signal { name: "WINCH", number: libc::SIGWINCH },
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Signal {
    name: &'static str,
    pub number: c_int,
}

impl Signal {
    pub const TERM: Self = Self { name: "TERM", number: libc::SIGTERM };

    /// With or without the prefix `SIG`, in any case.
    pub fn parse(text: &str) -> Result<Self, String> {
        let upper = text.to_ascii_uppercase();
        let name = upper.strip_prefix("SIG").unwrap_or(&upper);
        SIGNALS.into_iter().find(|signal| signal.name == name).ok_or_else(|| {
            let names: Vec<&str> = SIGNALS.iter().map(|signal| signal.name).collect();
            format!("{text:?} is not one of {}", names.join(", "))
        })
    }
}

impl fmt::Display for Signal {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "SIG{}", self.name)
    }
}
