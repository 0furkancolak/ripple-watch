//! For systems such as macOS that watch a whole tree with a single registration.

use std::path::Path;

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};

use crate::ignore_rules::IgnoreRules;

pub fn watch(backend: &mut RecommendedWatcher, top: &Path, _rules: &mut IgnoreRules) -> notify::Result<()> {
    backend.watch(top, RecursiveMode::Recursive)
}

/// The registration already covers directories that appear later.
pub fn follow(
    _backend: &mut RecommendedWatcher,
    _top: &Path,
    _rules: &mut IgnoreRules,
    _event: &Event,
) -> notify::Result<()> {
    Ok(())
}
