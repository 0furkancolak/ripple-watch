//! Goes through a tree without entering ignored directories or following links.

use std::fs::{self, Metadata};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::ignore_rules::IgnoreRules;

pub struct Walk<'a> {
    rules: &'a mut IgnoreRules,
    pending_directories: Vec<PathBuf>,
    pending_entries: Vec<PathBuf>,
    /// What exists but could not be looked at.
    unreadable: Vec<PathBuf>,
}

pub struct Entry {
    pub path: PathBuf,
    pub metadata: Metadata,
}

impl<'a> Walk<'a> {
    pub fn below(directory: &Path, rules: &'a mut IgnoreRules) -> Self {
        Self {
            rules,
            pending_directories: vec![directory.to_path_buf()],
            pending_entries: Vec::new(),
            unreadable: Vec::new(),
        }
    }

    pub fn into_unreadable(self) -> Vec<PathBuf> {
        self.unreadable
    }

    /// Returns false when there is nothing left.
    fn open_next_directory(&mut self) -> bool {
        let Some(directory) = self.pending_directories.pop() else {
            return false;
        };
        match read_directory(&directory) {
            Ok(entries) => self.pending_entries = entries,
            Err(error) => self.note_problem(directory, &error),
        }
        true
    }

    fn note_problem(&mut self, path: PathBuf, error: &std::io::Error) {
        // Files may disappear at any time.
        if error.kind() != ErrorKind::NotFound {
            self.unreadable.push(path);
        }
    }
}

impl Iterator for Walk<'_> {
    type Item = Entry;

    fn next(&mut self) -> Option<Entry> {
        loop {
            let Some(path) = self.pending_entries.pop() else {
                if self.open_next_directory() {
                    continue;
                }
                return None;
            };
            if self.rules.is_ignored(&path) {
                continue;
            }
            match path.symlink_metadata() {
                Ok(metadata) => {
                    if metadata.is_dir() {
                        self.pending_directories.push(path.clone());
                    }
                    return Some(Entry { path, metadata });
                }
                Err(error) => self.note_problem(path, &error),
            }
        }
    }
}

fn read_directory(directory: &Path) -> std::io::Result<Vec<PathBuf>> {
    fs::read_dir(directory)?.map(|entry| Ok(entry?.path())).collect()
}
