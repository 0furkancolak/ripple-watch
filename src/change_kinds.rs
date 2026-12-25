//! Sorts changes into created, removed and changed files.
//!
//! The kinds that the operating system reports are of little use: editors save by moving a new file
//! into place, and FSEvents puts several steps into one report. What counts is whether a file was
//! there before and is there now.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::rule::ChangeKind;

#[cfg(test)]
mod tests;

/// After more changes than that everything counts, to limit the memory.
const MAX_CHANGES: usize = 100_000;

pub struct KindFilter {
    accepted: Vec<ChangeKind>,
    known: BTreeSet<PathBuf>,
    /// Changes that have not been judged yet.
    changed: BTreeSet<PathBuf>,
    has_missed_changes: bool,
}

#[derive(Debug, PartialEq)]
pub enum Judged {
    /// The files whose change counts, possibly none.
    Files(Vec<PathBuf>),
    /// Something else may have changed too, so the files say too little.
    Unknown(Vec<PathBuf>),
}

impl KindFilter {
    pub fn new(accepted: &[ChangeKind], known: BTreeSet<PathBuf>) -> Self {
        Self { accepted: accepted.to_vec(), known, changed: BTreeSet::new(), has_missed_changes: false }
    }

    pub fn note(&mut self, path: PathBuf) {
        if self.changed.len() < MAX_CHANGES {
            self.changed.insert(path);
        } else {
            self.has_missed_changes = true;
        }
    }

    pub fn note_unknown(&mut self) {
        self.has_missed_changes = true;
    }

    /// Takes note of a change that does not count for another reason.
    pub fn absorb(&mut self, path: &Path) {
        self.judge(path);
    }

    /// Judges everything since the last call. `list_files` is only asked if the filter has lost track.
    pub fn settle(&mut self, list_files: impl FnOnce() -> BTreeSet<PathBuf>) -> Judged {
        let mut files = Vec::new();
        for path in std::mem::take(&mut self.changed) {
            files.extend(self.judge(&path));
        }
        if std::mem::take(&mut self.has_missed_changes) {
            self.known = list_files();
            return Judged::Unknown(files);
        }
        Judged::Files(files)
    }

    fn judge(&mut self, path: &Path) -> Vec<PathBuf> {
        match path.symlink_metadata() {
            // Its files are reported one by one.
            Ok(metadata) if metadata.is_dir() => Vec::new(),
            Ok(_) if self.known.insert(path.to_path_buf()) => self.accept(ChangeKind::Create, [path.into()]),
            Ok(_) => self.accept(ChangeKind::Change, [path.into()]),
            Err(_) => {
                let removed = self.take_below(path);
                self.accept(ChangeKind::Remove, removed)
            }
        }
    }

    fn accept(&self, kind: ChangeKind, paths: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
        if self.accepted.contains(&kind) { paths.into_iter().collect() } else { Vec::new() }
    }

    /// The path itself, or all files of a directory that was moved away as a whole.
    fn take_below(&mut self, path: &Path) -> Vec<PathBuf> {
        let is_below = |known: &&PathBuf| known.starts_with(path);
        // Paths are sorted component by component, so everything below a directory follows it.
        let removed: Vec<PathBuf> =
            self.known.range(path.to_path_buf()..).take_while(is_below).cloned().collect();
        for file in &removed {
            self.known.remove(file);
        }
        removed
    }
}
