//! Recognises late reports about changes that a run has already seen.
//!
//! FSEvents on macOS may deliver an event well after the change. A file that the previous run wrote
//! while stopping would then look like a new change and restart the command forever.

use std::io;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use crate::file_facts;

#[cfg(test)]
mod tests;

/// File timestamps may lag behind the clock by one kernel tick: 10 ms at most, 16 ms on Windows.
const TIMESTAMP_LAG: Duration = Duration::from_millis(20);

pub struct StartMark {
    time: SystemTime,
    trusted_from: Instant,
}

impl StartMark {
    /// Call right before starting a run. The pause guarantees that every change made after it
    /// carries a timestamp later than the mark. Events that arrive after `window` are not judged.
    pub fn place(window: Duration) -> Self {
        let mark = Self { time: SystemTime::now(), trusted_from: Instant::now() + window };
        thread::sleep(TIMESTAMP_LAG);
        mark
    }

    /// True if `path` last changed before the mark, so the current run started with that state.
    pub fn is_later_than_change_of(&self, path: &Path) -> bool {
        Instant::now() < self.trusted_from
            && change_time(path).is_some_and(|change_time| change_time < self.time)
    }
}

/// What is known about the time of a change.
#[derive(Clone, Copy)]
pub enum Evidence {
    /// The file system stored it.
    Timestamps,
    /// The change was found by a scan, and an earlier scan at this time had not found it. Clocks of
    /// file servers do not matter then.
    UnchangedAt(SystemTime),
}

impl Evidence {
    pub fn allows_change_before(self, path: &Path, end: SystemTime) -> bool {
        match self {
            Self::Timestamps => change_time(path).is_some_and(|change_time| change_time <= end),
            Self::UnchangedAt(time) => time <= end,
        }
    }

    /// How long after `start` the path changed. The time of the report stands in when nothing better
    /// is known, although a busy machine delivers some reports much later than others.
    pub fn time_from(self, start: Instant, path: &Path) -> Duration {
        let until_report = start.elapsed();
        let Self::Timestamps = self else {
            return until_report;
        };
        change_time(path)
            .and_then(|change_time| change_time.elapsed().ok())
            .filter(|age| *age <= until_report + TIMESTAMP_LAG)
            .map_or(until_report, |age| until_report.saturating_sub(age))
    }
}

/// When the path was changed or, if it is gone, when something was last removed around it.
/// `None` means unknown.
fn change_time(path: &Path) -> Option<SystemTime> {
    match path.symlink_metadata() {
        Ok(metadata) => file_facts::change_time(path, &metadata),
        Err(error) if is_missing(&error) => {
            path.ancestors().skip(1).find_map(|ancestor| ancestor.metadata().ok())?.modified().ok()
        }
        Err(_) => None,
    }
}

fn is_missing(error: &io::Error) -> bool {
    matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory)
}
