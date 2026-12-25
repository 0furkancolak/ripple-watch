//! Finds the files that came with a new directory. Nothing reports them one by one if the
//! directory was moved here, or if they were created before the directory was watched.

use std::path::{Path, PathBuf};

use notify::EventKind;
use notify::event::ModifyKind;

use super::extensions::Extensions;
use crate::ignore_rules::IgnoreRules;
use crate::walk::Walk;

/// More than fit into the list for the command anyway.
const MAX_FILES: usize = 5000;

pub fn may_bring_files(kind: EventKind, path: &Path) -> bool {
    matches!(kind, EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(_))) && is_directory(path)
}

pub fn files_below(directory: &Path, rules: &mut IgnoreRules, extensions: &Extensions) -> Vec<PathBuf> {
    Walk::below(directory, rules)
        .filter(|entry| !entry.metadata.is_dir() && extensions.accept(&entry.path))
        .map(|entry| entry.path)
        .take(MAX_FILES)
        .collect()
}

/// Links are not followed, just as when watching.
fn is_directory(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|metadata| metadata.is_dir())
}
