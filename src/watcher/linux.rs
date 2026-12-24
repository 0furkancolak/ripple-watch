//! inotify watches single directories, so every directory of a tree is registered one by one.
//! This keeps ignored directories out, which saves watches and avoids errors for unreadable ones.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use notify::event::ModifyKind;
use notify::{ErrorKind, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::ignore_rules::{IGNORE_FILE, IgnoreRules};
use crate::report;

pub fn watch(backend: &mut RecommendedWatcher, top: &Path, rules: &mut IgnoreRules) -> notify::Result<()> {
    backend.watch(top, RecursiveMode::NonRecursive)?;
    watch_below(backend, top, rules)
}

/// Registers directories that an event brought into the tree.
pub fn follow(
    backend: &mut RecommendedWatcher,
    top: &Path,
    rules: &mut IgnoreRules,
    event: &Event,
) -> notify::Result<()> {
    if event.need_rescan() {
        return watch_below(backend, top, rules);
    }
    for path in event.paths.iter().filter(|path| path.starts_with(top)) {
        if path.file_name().is_some_and(|name| name == IGNORE_FILE) {
            // A directory may just have stopped being ignored.
            watch_below(backend, top, rules)?;
        } else if may_add_directory(event.kind)
            && is_directory(path)
            && !rules.is_ignored(path)
            && try_watch(backend, path)?
        {
            watch_below(backend, path, rules)?;
        }
    }
    Ok(())
}

fn may_add_directory(kind: EventKind) -> bool {
    matches!(kind, EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(_)))
}

fn watch_below(
    backend: &mut RecommendedWatcher,
    directory: &Path,
    rules: &mut IgnoreRules,
) -> notify::Result<()> {
    let mut pending = vec![directory.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for child in child_directories(&directory) {
            if !rules.is_ignored(&child) && try_watch(backend, &child)? {
                pending.push(child);
            }
        }
    }
    Ok(())
}

/// Returns false for a directory that cannot be watched but should not stop the program.
fn try_watch(backend: &mut RecommendedWatcher, directory: &Path) -> notify::Result<bool> {
    let Err(error) = backend.watch(directory, RecursiveMode::NonRecursive) else {
        return Ok(true);
    };
    match &error.kind {
        // Directories may disappear while the tree is being read.
        ErrorKind::PathNotFound => Ok(false),
        ErrorKind::Io(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(false),
        ErrorKind::Io(cause) if cause.kind() == io::ErrorKind::PermissionDenied => {
            report::warning(&format!("not watching {directory:?}: {cause}"));
            Ok(false)
        }
        _ => Err(error),
    }
}

/// Links are not followed, as with FSEvents on macOS.
fn child_directories(directory: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect()
}

fn is_directory(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|metadata| metadata.is_dir())
}
