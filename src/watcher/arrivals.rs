//! Finds the files that came with a new directory. Nothing reports them one by one if the
//! directory was moved here, or if they were created before the directory was watched.

use std::fs;
use std::path::{Path, PathBuf};

use notify::EventKind;
use notify::event::ModifyKind;

use super::extensions::Extensions;
use crate::ignore_rules::IgnoreRules;

/// More than fit into the list for the command anyway.
const MAX_FILES: usize = 5000;

pub fn may_bring_files(kind: EventKind, path: &Path) -> bool {
    matches!(kind, EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(_))) && is_directory(path)
}

pub fn files_below(directory: &Path, rules: &mut IgnoreRules, extensions: &Extensions) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![directory.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for path in children(&directory) {
            if rules.is_ignored(&path) {
                continue;
            }
            if is_directory(&path) {
                pending.push(path);
            } else if extensions.accept(&path) {
                files.push(path);
            }
            if files.len() == MAX_FILES {
                return files;
            }
        }
    }
    files
}

fn children(directory: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(directory).into_iter().flatten().flatten();
    entries.map(|entry| entry.path()).collect()
}

/// Links are not followed, just as when watching.
fn is_directory(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|metadata| metadata.is_dir())
}
