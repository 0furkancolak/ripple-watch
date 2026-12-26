//! What the system tells this program while it runs.

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::listen;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::listen;

pub enum SystemEvent {
    /// Only saves time, because a running command is also checked regularly.
    #[cfg_attr(windows, expect(dead_code, reason = "Windows does not report it"))]
    ChildEnded,
    /// The number of the signal that asked for it.
    EndRequested(u8),
}
