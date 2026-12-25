//! Limits the watched trees to files with certain extensions.

use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct Extensions {
    /// Empty means that every file counts.
    accepted: Vec<String>,
    /// Never counts, whatever its extension is.
    excluded: Option<PathBuf>,
}

impl Extensions {
    pub fn new(accepted: &[String]) -> Self {
        Self { accepted: accepted.to_vec(), excluded: None }
    }

    pub fn exclude(&mut self, path: PathBuf) {
        self.excluded = Some(path);
    }

    pub fn accept(&self, path: &Path) -> bool {
        if self.excluded.as_deref() == Some(path) {
            return false;
        }
        self.accepted.is_empty()
            || path
                .extension()
                .is_some_and(|extension| self.accepted.iter().any(|known| extension == known.as_str()))
    }
}
