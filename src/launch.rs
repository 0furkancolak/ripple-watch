//! Finds programs and shells the way the system does.

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::{can_find, check, command_for, shell};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{can_find, check, command_for, shell};
