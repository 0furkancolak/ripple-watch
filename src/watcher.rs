//! Watches the requested paths and picks the events that matter.

use std::error::Error;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use ignore::gitignore::Gitignore;
use notify::{Config, Event, EventHandler, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::ignore_rules::{self, IgnoreRules};

#[cfg(test)]
mod tests;

pub struct FileWatcher {
    /// Dropping it would end the watch.
    _backend: RecommendedWatcher,
    roots: Vec<Root>,
}

struct Root {
    /// The directory handed to the operating system.
    directory: PathBuf,
    identity: Identity,
    target: Target,
}

enum Target {
    /// Editors replace files on save, which ends a watch on the file itself. Watching the parent
    /// directory survives that.
    File(PathBuf),
    Tree(Box<IgnoreRules>),
}

#[derive(PartialEq)]
struct Identity {
    device: u64,
    inode: u64,
}

#[derive(Debug, PartialEq)]
pub enum Change {
    Path(PathBuf),
    /// The operating system dropped events, so anything may have changed.
    Unknown,
}

impl FileWatcher {
    pub fn start(
        paths: &[PathBuf],
        ignore_patterns: &[String],
        handler: impl EventHandler,
    ) -> Result<Self, Box<dyn Error>> {
        let base = std::env::current_dir()?.canonicalize()?;
        let extra = ignore_rules::compile_patterns(ignore_patterns, &base)
            .map_err(|error| format!("invalid ignore pattern: {error}"))?;
        let mut roots = paths
            .iter()
            .map(|path| Root::new(path, &extra).map_err(|error| format!("cannot watch {path:?}: {error}")))
            .collect::<Result<Vec<_>, _>>()?;
        // The last mode registered for a directory wins, and a tree must stay recursive.
        roots.sort_by_key(|root| matches!(root.target, Target::Tree(_)));

        // FSEvents on macOS does not follow links either.
        let config = Config::default().with_follow_symlinks(false);
        let mut backend = RecommendedWatcher::new(handler, config)?;
        for root in &roots {
            backend
                .watch(&root.directory, root.recursive_mode())
                .map_err(|error| format!("cannot watch {:?}: {error}", root.directory))?;
        }
        Ok(Self { _backend: backend, roots })
    }

    pub fn relevant_change(&mut self, event: &Event) -> Option<Change> {
        if event.need_rescan() {
            return Some(Change::Unknown);
        }
        // The command reads the files it works on, which must not trigger the next run.
        if matches!(event.kind, EventKind::Access(_)) {
            return None;
        }
        event
            .paths
            .iter()
            .find(|path| self.roots.iter_mut().any(|root| root.covers(path)))
            .map(|path| Change::Path(path.clone()))
    }

    /// Finds a watched directory that was deleted, moved or replaced. Its watch is dead, and going
    /// on would look like nothing ever changes.
    pub fn lost_directory(&self, event: &Event) -> Option<&Path> {
        self.roots
            .iter()
            .filter(|root| event.paths.contains(&root.directory))
            .find(|root| !root.is_in_place())
            .map(|root| root.directory.as_path())
    }
}

impl Root {
    fn new(path: &Path, extra: &Gitignore) -> io::Result<Self> {
        // Events carry resolved paths on macOS, where /tmp is a link to /private/tmp.
        let path = path.canonicalize()?;
        let (directory, target) = if path.is_dir() {
            let rules = IgnoreRules::new(path.clone(), extra.clone());
            (path, Target::Tree(Box::new(rules)))
        } else {
            let parent = path.parent().unwrap_or(&path).to_path_buf();
            (parent, Target::File(path))
        };
        Ok(Self { identity: Identity::of(&directory)?, directory, target })
    }

    fn recursive_mode(&self) -> RecursiveMode {
        match self.target {
            Target::File(_) => RecursiveMode::NonRecursive,
            Target::Tree(_) => RecursiveMode::Recursive,
        }
    }

    fn covers(&mut self, path: &Path) -> bool {
        match &mut self.target {
            Target::File(file) => path == file,
            Target::Tree(rules) => path != self.directory && !rules.is_ignored(path),
        }
    }

    fn is_in_place(&self) -> bool {
        Identity::of(&self.directory).is_ok_and(|identity| identity == self.identity)
    }
}

impl Identity {
    fn of(path: &Path) -> io::Result<Self> {
        let metadata = path.metadata()?;
        Ok(Self { device: metadata.dev(), inode: metadata.ino() })
    }
}
