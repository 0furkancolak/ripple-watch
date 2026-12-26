use std::fs::Metadata;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::{Duration, SystemTime};

use super::{FileId, Fingerprint};

const NANOS_PER_SECOND: i128 = 1_000_000_000;

/// The file or link itself.
pub fn id_of_entry(path: &Path) -> io::Result<FileId> {
    path.symlink_metadata().map(|metadata| id_from(&metadata))
}

/// What a link leads to.
pub fn id_of_target(path: &Path) -> io::Result<FileId> {
    path.metadata().map(|metadata| id_from(&metadata))
}

fn id_from(metadata: &Metadata) -> FileId {
    FileId { device: metadata.dev(), number: metadata.ino() }
}

/// `metadata` has to belong to `path`.
pub fn fingerprint(_path: &Path, metadata: &Metadata) -> Fingerprint {
    Fingerprint {
        modified_nanos: nanos(metadata.mtime(), metadata.mtime_nsec()),
        changed_nanos: nanos(metadata.ctime(), metadata.ctime_nsec()),
        number: metadata.ino(),
    }
}

fn nanos(seconds: i64, nanoseconds: i64) -> i128 {
    i128::from(seconds) * NANOS_PER_SECOND + i128::from(nanoseconds)
}

/// Unlike the modification time, this one also covers renames and cannot be set by programs.
/// `metadata` has to belong to `path`.
pub fn change_time(_path: &Path, metadata: &Metadata) -> Option<SystemTime> {
    let seconds = u64::try_from(metadata.ctime()).ok()?;
    let nanoseconds = u32::try_from(metadata.ctime_nsec()).ok()?;
    // A file system that stores whole seconds is too coarse for the comparison.
    (nanoseconds != 0).then(|| SystemTime::UNIX_EPOCH + Duration::new(seconds, nanoseconds))
}
