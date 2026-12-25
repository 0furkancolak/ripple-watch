//! Watches the requested paths and picks the events that matter.

use std::error::Error;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ignore::gitignore::Gitignore;
use notify::{Event, EventHandler, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::ignore_rules::{self, IgnoreRules};
use crate::rule::Rule;

mod arrivals;
mod extensions;
use extensions::Extensions;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as tree;

#[cfg(not(target_os = "linux"))]
mod recursive;
#[cfg(not(target_os = "linux"))]
use recursive as tree;

#[cfg(test)]
mod tests;

/// What to watch, in a form that does not depend on the current directory.
pub struct Selection {
    /// Patterns from the command line are relative to it.
    base: PathBuf,
    paths: Vec<PathBuf>,
    ignored: Gitignore,
    extensions: Extensions,
}

/// Moves to the thread of its rule.
pub type Backend = Box<dyn Watcher + Send>;

pub struct FileWatcher {
    backend: Backend,
    extensions: Extensions,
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

/// A new directory may get the inode number of a deleted one, but not its creation time.
#[derive(PartialEq)]
struct Identity {
    device: u64,
    inode: u64,
    /// Not every file system stores it.
    created: Option<SystemTime>,
}

#[derive(Debug, PartialEq)]
pub enum Change {
    Paths {
        /// What the event was about, never empty.
        reported: Vec<PathBuf>,
        /// The files to tell the command about, including those that came with a new directory.
        affected: Vec<PathBuf>,
    },
    /// The operating system dropped events, so anything may have changed.
    Unknown,
}

impl Selection {
    pub fn new(rule: &Rule) -> Result<Self, Box<dyn Error>> {
        let base = std::env::current_dir()?.canonicalize()?;
        let ignored = ignore_rules::compile_patterns(&rule.all_ignore_patterns(), &base)
            .map_err(|error| format!("invalid ignore pattern: {error}"))?;
        let paths = rule.paths.iter().map(|path| base.join(path)).collect();
        Ok(Self { base, paths, ignored, extensions: Extensions::new(&rule.extensions) })
    }

    pub fn base(&self) -> &Path {
        &self.base
    }

    pub fn exists(&self) -> bool {
        self.base.exists() && self.paths.iter().all(|path| path.exists())
    }
}

/// Connects to the operating system's notifications.
pub fn native_backend(handler: impl EventHandler) -> notify::Result<Backend> {
    // FSEvents on macOS does not follow links either.
    let config = notify::Config::default().with_follow_symlinks(false);
    Ok(Box::new(RecommendedWatcher::new(handler, config)?))
}

impl FileWatcher {
    pub fn start(selection: &Selection, mut backend: Backend) -> Result<Self, Box<dyn Error>> {
        let mut roots = selection
            .paths
            .iter()
            .map(|path| {
                Root::new(path, &selection.ignored).map_err(|error| format!("cannot watch {path:?}: {error}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        // The last mode registered for a directory wins, and a tree must stay recursive.
        roots.sort_by_key(|root| matches!(root.target, Target::Tree(_)));

        for root in &mut roots {
            root.register(&mut *backend)
                .map_err(|error| format!("cannot watch {:?}: {error}", root.directory))?;
        }
        Ok(Self { backend, extensions: selection.extensions.clone(), roots })
    }

    /// Keeps the watch complete and tells whether the event is a change that matters.
    pub fn process(&mut self, event: &Event) -> notify::Result<Option<Change>> {
        // The command reads the files it works on, which must not trigger the next run.
        if matches!(event.kind, EventKind::Access(_)) {
            return Ok(None);
        }
        for root in &mut self.roots {
            root.follow(&mut *self.backend, event)?;
        }
        if event.need_rescan() {
            return Ok(Some(Change::Unknown));
        }
        let mut reported = Vec::new();
        let mut affected = Vec::new();
        for path in &event.paths {
            let files = self.files_affected_by(path, event.kind);
            if !files.is_empty() {
                reported.push(path.clone());
                affected.extend(files);
            }
        }
        Ok((!reported.is_empty()).then_some(Change::Paths { reported, affected }))
    }

    fn files_affected_by(&mut self, path: &Path, kind: EventKind) -> Vec<PathBuf> {
        let extensions = &self.extensions;
        self.roots.iter_mut().flat_map(|root| root.files_affected_by(path, kind, extensions)).collect()
    }

    /// Finds a watched directory that was deleted, moved or replaced. Its watch is dead, and going
    /// on would look like nothing ever changes. A moved parent directory causes no event, so this
    /// has to be asked regularly.
    pub fn lost_directory(&self) -> Option<&Path> {
        self.roots.iter().find(|root| !root.is_in_place()).map(|root| root.directory.as_path())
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

    fn register(&mut self, backend: &mut dyn Watcher) -> notify::Result<()> {
        match &mut self.target {
            Target::File(_) => backend.watch(&self.directory, RecursiveMode::NonRecursive),
            Target::Tree(rules) => tree::watch(backend, &self.directory, rules),
        }
    }

    fn follow(&mut self, backend: &mut dyn Watcher, event: &Event) -> notify::Result<()> {
        match &mut self.target {
            Target::File(_) => Ok(()),
            Target::Tree(rules) => tree::follow(backend, &self.directory, rules, event),
        }
    }

    /// The path itself if it matters, and the files that came with it if it is a new directory.
    fn files_affected_by(&mut self, path: &Path, kind: EventKind, extensions: &Extensions) -> Vec<PathBuf> {
        let rules = match &mut self.target {
            Target::File(file) if path == file => return vec![path.to_path_buf()],
            Target::File(_) => return Vec::new(),
            Target::Tree(rules) => rules,
        };
        if path == self.directory || rules.is_ignored(path) {
            return Vec::new();
        }
        let mut files = Vec::new();
        if extensions.accept(path) {
            files.push(path.to_path_buf());
        }
        if arrivals::may_bring_files(kind, path) {
            files.extend(arrivals::files_below(path, rules, extensions));
        }
        files
    }

    fn is_in_place(&self) -> bool {
        Identity::of(&self.directory).is_ok_and(|identity| identity == self.identity)
    }
}

impl Identity {
    fn of(path: &Path) -> io::Result<Self> {
        let metadata = path.metadata()?;
        Ok(Self { device: metadata.dev(), inode: metadata.ino(), created: metadata.created().ok() })
    }
}
