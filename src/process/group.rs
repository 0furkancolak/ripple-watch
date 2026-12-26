//! Everything that one command starts, so that it can be asked to end and be killed together.

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::ProcessGroup;

#[cfg(windows)]
mod job;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::ProcessGroup;
