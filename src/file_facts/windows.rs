use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::mem;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::time::{Duration, SystemTime};

use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_BASIC_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_READ_ATTRIBUTES, FileBasicInfo, GetFileInformationByHandle, GetFileInformationByHandleEx,
};

use super::{FileId, Fingerprint};

/// Windows counts from the year 1601 in steps of 100 nanoseconds.
const STEPS_UNTIL_1970: i64 = 116_444_736_000_000_000;
const NANOS_PER_STEP: i128 = 100;
const NANOS_PER_SECOND: u64 = 1_000_000_000;

/// The file or link itself.
pub fn id_of_entry(path: &Path) -> io::Result<FileId> {
    id_of(&open_entry(path)?)
}

/// What a link leads to.
pub fn id_of_target(path: &Path) -> io::Result<FileId> {
    id_of(&open(path, FILE_FLAG_BACKUP_SEMANTICS)?)
}

/// Falls back to the metadata alone if the file cannot be opened.
pub fn fingerprint(path: &Path, metadata: &Metadata) -> Fingerprint {
    read_fingerprint(path).unwrap_or_else(|_| Fingerprint {
        modified_nanos: metadata.modified().ok().and_then(nanos_from_time).unwrap_or_default(),
        ..Fingerprint::default()
    })
}

fn read_fingerprint(path: &Path) -> io::Result<Fingerprint> {
    let file = open_entry(path)?;
    let times = times_of(&file)?;
    Ok(Fingerprint {
        modified_nanos: nanos_since_1970(times.LastWriteTime),
        changed_nanos: nanos_since_1970(times.ChangeTime),
        number: id_of(&file)?.number,
    })
}

/// Unlike the modification time, this one also covers renames.
pub fn change_time(path: &Path, _metadata: &Metadata) -> Option<SystemTime> {
    let times = times_of(&open_entry(path).ok()?).ok()?;
    let nanos = u64::try_from(nanos_since_1970(times.ChangeTime)).ok()?;
    // A file system that stores whole seconds is too coarse for the comparison.
    (nanos % NANOS_PER_SECOND != 0).then(|| SystemTime::UNIX_EPOCH + Duration::from_nanos(nanos))
}

fn open_entry(path: &Path) -> io::Result<File> {
    open(path, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
}

/// Directories can only be opened with the flag for backups. Nobody is kept from using the file.
fn open(path: &Path, flags: u32) -> io::Result<File> {
    OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES).custom_flags(flags).open(path)
}

fn id_of(file: &File) -> io::Result<FileId> {
    let mut facts = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the file is open and `facts` outlives the call.
    match unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut facts) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(FileId {
            device: facts.dwVolumeSerialNumber.into(),
            number: u64::from(facts.nFileIndexHigh) << u32::BITS | u64::from(facts.nFileIndexLow),
        }),
    }
}

fn times_of(file: &File) -> io::Result<FILE_BASIC_INFO> {
    let mut times = FILE_BASIC_INFO::default();
    let size = u32::try_from(mem::size_of_val(&times)).unwrap_or(u32::MAX);
    // SAFETY: the pointer and the size describe `times`, which has the type of this class.
    let result = unsafe {
        GetFileInformationByHandleEx(file.as_raw_handle(), FileBasicInfo, (&raw mut times).cast(), size)
    };
    match result {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(times),
    }
}

fn nanos_since_1970(steps: i64) -> i128 {
    i128::from(steps - STEPS_UNTIL_1970) * NANOS_PER_STEP
}

fn nanos_from_time(time: SystemTime) -> Option<i128> {
    let since_1970 = time.duration_since(SystemTime::UNIX_EPOCH).ok()?;
    i128::try_from(since_1970.as_nanos()).ok()
}
