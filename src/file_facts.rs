//! What the system knows about a file beyond the metadata of the standard library.

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::{change_time, fingerprint, id_of_entry, id_of_target};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{change_time, fingerprint, id_of_entry, id_of_target};

/// Stays the same when a file is renamed and differs for the file that replaces it.
#[derive(Debug, PartialEq)]
pub struct FileId {
    device: u64,
    number: u64,
}

/// Differs after every change of a file, even if a program sets the modification time back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fingerprint {
    modified_nanos: i128,
    changed_nanos: i128,
    number: u64,
}
