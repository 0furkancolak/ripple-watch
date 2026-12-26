//! Finds changes by comparing the files with what they were like before. Needed where the system
//! reports nothing, for example when another machine changes a file on a network drive.

use std::collections::BTreeMap;
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use crate::file_facts::{self, Fingerprint};

#[cfg(test)]
mod tests;

pub struct Scanner {
    interval: Duration,
    next: Instant,
    /// Everything that changed before is known.
    latest: SystemTime,
    known: BTreeMap<PathBuf, State>,
}

#[derive(Default)]
pub struct Snapshot {
    pub states: BTreeMap<PathBuf, State>,
    /// Nothing is known about these and what is below them.
    pub unreadable: Vec<PathBuf>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Its own times change with its content, which is looked at anyway.
    Directory,
    File {
        length: u64,
        fingerprint: Fingerprint,
    },
}

impl State {
    /// `metadata` has to belong to `path`.
    pub fn of(path: &Path, metadata: &Metadata) -> Self {
        if metadata.is_dir() {
            return Self::Directory;
        }
        Self::File { length: metadata.len(), fingerprint: file_facts::fingerprint(path, metadata) }
    }
}

impl Scanner {
    pub fn new(interval: Duration, take_snapshot: impl FnOnce() -> Snapshot) -> Self {
        let latest = SystemTime::now();
        let known = take_snapshot().states;
        Self { interval, next: Instant::now() + interval, latest, known }
    }

    pub fn time_until_next(&self) -> Duration {
        self.next.saturating_duration_since(Instant::now())
    }

    pub fn hurry(&mut self) {
        self.next = Instant::now();
    }

    /// Returns what has changed and the time of the scan before.
    pub fn scan(&mut self, take_snapshot: impl FnOnce() -> Snapshot) -> (Vec<PathBuf>, SystemTime) {
        let start = SystemTime::now();
        let changed = self.compare(take_snapshot());
        // A slow drive gets a rest after every scan.
        self.next = Instant::now() + self.interval;
        (changed, std::mem::replace(&mut self.latest, start))
    }

    fn compare(&mut self, mut snapshot: Snapshot) -> Vec<PathBuf> {
        // A drive that is gone for a moment has not lost its files.
        for (path, state) in &self.known {
            if snapshot.unreadable.iter().any(|unreadable| path.starts_with(unreadable)) {
                snapshot.states.entry(path.clone()).or_insert_with(|| state.clone());
            }
        }
        let known = std::mem::replace(&mut self.known, snapshot.states);
        let removed = known.keys().filter(|path| !self.known.contains_key(*path));
        let changed = self.known.iter().filter(|(path, state)| known.get(*path) != Some(*state));
        removed.chain(changed.map(|(path, _)| path)).cloned().collect()
    }
}
