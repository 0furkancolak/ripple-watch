//! Limits the watched trees to files with certain extensions.

use std::fs;
use std::path::Path;

use notify::EventKind;
use notify::event::ModifyKind;

use crate::ignore_rules::IgnoreRules;

#[derive(Clone)]
pub struct Extensions {
    /// Empty means that every file counts.
    accepted: Vec<String>,
}

impl Extensions {
    pub fn new(accepted: &[String]) -> Self {
        Self { accepted: accepted.to_vec() }
    }

    pub fn cover(&self, path: &Path, kind: EventKind, rules: &mut IgnoreRules) -> bool {
        // A directory that appears may bring files along that are not reported one by one.
        let may_bring_files = matches!(kind, EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(_)));
        self.accept(path) || (may_bring_files && self.accept_any_below(path, rules))
    }

    fn accept(&self, path: &Path) -> bool {
        self.accepted.is_empty()
            || path
                .extension()
                .is_some_and(|extension| self.accepted.iter().any(|known| extension == known.as_str()))
    }

    fn accept_any_below(&self, directory: &Path, rules: &mut IgnoreRules) -> bool {
        let mut pending = vec![directory.to_path_buf()];
        while let Some(path) = pending.pop() {
            // Links are not followed, neither here nor when watching.
            if !path.symlink_metadata().is_ok_and(|metadata| metadata.is_dir()) {
                if self.accept(&path) && !rules.is_ignored(&path) {
                    return true;
                }
            } else if !rules.is_ignored(&path)
                && let Ok(entries) = fs::read_dir(&path)
            {
                pending.extend(entries.flatten().map(|entry| entry.path()));
            }
        }
        false
    }
}
