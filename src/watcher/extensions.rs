//! Limits the watched trees to files with certain extensions.

use std::path::Path;

#[derive(Clone)]
pub struct Extensions {
    /// Empty means that every file counts.
    accepted: Vec<String>,
}

impl Extensions {
    pub fn new(accepted: &[String]) -> Self {
        Self { accepted: accepted.to_vec() }
    }

    pub fn accept(&self, path: &Path) -> bool {
        self.accepted.is_empty()
            || path
                .extension()
                .is_some_and(|extension| self.accepted.iter().any(|known| extension == known.as_str()))
    }
}
