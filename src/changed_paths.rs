//! Collects the paths that led to a run and hands them to the command.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

#[cfg(test)]
mod tests;

/// One path per line.
const PATHS_VARIABLE: &str = "RIPPLE_WATCH_CHANGED_PATHS";
/// Set to 1 when the list is incomplete, otherwise absent.
const TRUNCATED_VARIABLE: &str = "RIPPLE_WATCH_TRUNCATED";
/// Linux refuses to start a program with a variable of 128 KiB or more.
#[cfg(unix)]
const MAX_BYTES: usize = 32 * 1024;
/// Windows allows 32767 characters for a variable together with its name.
#[cfg(windows)]
const MAX_BYTES: usize = 32 * 1000;

/// A variable to set, or to remove if the value is `None`.
pub type Variable = (&'static str, Option<OsString>);

#[derive(Clone, Default)]
pub struct ChangedPaths {
    paths: BTreeSet<PathBuf>,
    /// Including one line break per path.
    bytes: usize,
    is_truncated: bool,
}

impl ChangedPaths {
    pub fn add(&mut self, path: PathBuf) {
        let bytes = path.as_os_str().as_encoded_bytes();
        let length = bytes.len() + 1;
        if self.paths.contains(&path) {
            return;
        }
        // A line break inside of a path would read as two paths.
        if bytes.contains(&b'\n') || self.bytes + length > MAX_BYTES {
            self.is_truncated = true;
            return;
        }
        self.bytes += length;
        self.paths.insert(path);
    }

    pub fn mark_incomplete(&mut self) {
        self.is_truncated = true;
    }

    pub fn is_empty(&self) -> bool {
        self.paths.is_empty() && !self.is_truncated
    }

    pub fn merge(&mut self, other: Self) {
        self.is_truncated |= other.is_truncated;
        other.paths.into_iter().for_each(|path| self.add(path));
    }

    pub fn paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.paths.iter()
    }

    pub fn is_truncated(&self) -> bool {
        self.is_truncated
    }

    /// Deleted files are of no use to a command that is given files.
    pub fn existing_files(&self) -> Vec<PathBuf> {
        self.paths.iter().filter(|path| path.is_file()).cloned().collect()
    }

    /// Always covers both variables, so that values of an outer ripple-watch never leak through.
    pub fn to_environment(&self) -> [Variable; 2] {
        let lines: Vec<&OsStr> = self.paths.iter().map(|path| path.as_os_str()).collect();
        let truncated = self.is_truncated.then(|| "1".into());
        [(PATHS_VARIABLE, Some(lines.join(OsStr::new("\n")))), (TRUNCATED_VARIABLE, truncated)]
    }
}
