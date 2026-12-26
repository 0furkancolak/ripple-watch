//! Watches the requested paths and picks the events that matter.

use std::collections::BTreeSet;
use std::error::Error;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use ignore::gitignore::Gitignore;
#[cfg(windows)]
use notify::event::ModifyKind;
use notify::{Event, EventHandler, EventKind, NullWatcher, RecommendedWatcher, RecursiveMode, Watcher};

use crate::file_facts::{self, FileId};
use crate::ignore_rules::{self, IgnoreRules, Reason};
use crate::resolved_path::resolve;
use crate::rule::Rule;
use crate::walk::Walk;

mod arrivals;
mod extensions;
mod scanner;
use extensions::Extensions;
use scanner::{Scanner, Snapshot, State};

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
    poll: Option<Duration>,
}

/// Moves to the thread of its rule.
pub type Backend = Box<dyn Watcher + Send>;

pub struct FileWatcher {
    backend: Backend,
    extensions: Extensions,
    roots: Vec<Root>,
    /// `None` if the operating system reports the changes.
    scanner: Option<Scanner>,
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

/// A new directory may get the number of a deleted one, but not its creation time.
#[derive(PartialEq)]
struct Identity {
    id: FileId,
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

/// Whether a path counts.
pub enum Verdict {
    Watched,
    Ignored(Reason),
    OtherExtension,
}

impl Selection {
    pub fn new(rule: &Rule) -> Result<Self, Box<dyn Error>> {
        let base = resolve(&std::env::current_dir()?)?;
        let ignored = ignore_rules::compile_patterns(&rule.all_ignore_patterns(), &base)
            .map_err(|error| format!("invalid ignore pattern: {error}"))?;
        let paths = rule.paths.iter().map(|path| base.join(path)).collect();
        Ok(Self { base, paths, ignored, extensions: Extensions::new(&rule.extensions), poll: rule.poll })
    }

    /// For a file that this program writes itself.
    pub fn exclude(&mut self, path: PathBuf) {
        self.extensions.exclude(path);
    }

    pub fn base(&self) -> &Path {
        &self.base
    }

    pub fn exists(&self) -> bool {
        self.base.exists() && self.paths.iter().all(|path| path.exists())
    }
}

/// For polling, which needs no notifications.
pub fn silent_backend() -> Backend {
    Box::new(NullWatcher)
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
        let extensions = selection.extensions.clone();
        let scanner =
            selection.poll.map(|interval| Scanner::new(interval, || take_snapshot(&mut roots, &extensions)));
        Ok(Self { backend, extensions, roots, scanner })
    }

    /// `None` without polling.
    pub fn time_until_scan(&self) -> Option<Duration> {
        self.scanner.as_ref().map(Scanner::time_until_next)
    }

    /// Makes the next scan due.
    pub fn hurry_scan(&mut self) {
        if let Some(scanner) = &mut self.scanner {
            scanner.hurry();
        }
    }

    /// Looks for changes if this watcher polls. Also returns the time of the scan before.
    pub fn scan(&mut self) -> Option<(Change, SystemTime)> {
        let scanner = self.scanner.as_mut()?;
        let (paths, previous) = scanner.scan(|| take_snapshot(&mut self.roots, &self.extensions));
        if paths.is_empty() {
            return None;
        }
        Some((Change::Paths { reported: paths.clone(), affected: paths }, previous))
    }

    /// Keeps the watch complete and tells whether the event is a change that matters.
    pub fn process(&mut self, event: &Event) -> notify::Result<Option<Change>> {
        // The command reads the files it works on, which must not trigger the next run.
        if matches!(event.kind, EventKind::Access(_)) {
            return Ok(None);
        }
        #[cfg(windows)]
        if is_echo_of_an_entry(event) {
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

    /// All files that count right now.
    pub fn files(&mut self) -> BTreeSet<PathBuf> {
        let states = take_snapshot(&mut self.roots, &self.extensions).states;
        states.into_iter().filter(|(_, state)| *state != State::Directory).map(|(path, _)| path).collect()
    }

    /// `path` has to be a resolved one.
    pub fn explain(&mut self, path: &Path) -> Verdict {
        let mut answer = Verdict::Ignored(Reason::Outside);
        for root in &mut self.roots {
            match root.explain(path, &self.extensions) {
                Verdict::Watched => return Verdict::Watched,
                // Says nothing about the other roots.
                Verdict::Ignored(Reason::Outside) => {}
                verdict => answer = verdict,
            }
        }
        answer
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

fn take_snapshot(roots: &mut [Root], extensions: &Extensions) -> Snapshot {
    let mut snapshot = Snapshot::default();
    for root in roots {
        root.add_to(&mut snapshot, extensions);
    }
    snapshot
}

impl Root {
    fn new(path: &Path, extra: &Gitignore) -> io::Result<Self> {
        // Events carry resolved paths on macOS, where /tmp is a link to /private/tmp.
        let path = resolve(path)?;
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
            Target::File(file) if path == file || is_same_file(path, file) => return vec![file.clone()],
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

    fn add_to(&mut self, snapshot: &mut Snapshot, extensions: &Extensions) {
        let rules = match &mut self.target {
            Target::File(file) => {
                if let Ok(metadata) = file.symlink_metadata() {
                    snapshot.states.insert(file.clone(), State::of(file, &metadata));
                }
                return;
            }
            Target::Tree(rules) => rules,
        };
        let mut walk = Walk::below(&self.directory, rules);
        for entry in walk.by_ref().filter(|entry| extensions.accept(&entry.path)) {
            let state = State::of(&entry.path, &entry.metadata);
            snapshot.states.insert(entry.path, state);
        }
        snapshot.unreadable.extend(walk.into_unreadable());
    }

    fn explain(&mut self, path: &Path, extensions: &Extensions) -> Verdict {
        let rules = match &mut self.target {
            Target::File(file) if path == file => return Verdict::Watched,
            Target::File(_) => return Verdict::Ignored(Reason::Outside),
            Target::Tree(rules) => rules,
        };
        match rules.reason_against(path) {
            Some(reason) => Verdict::Ignored(reason),
            None if path.is_dir() || extensions.accept(path) => Verdict::Watched,
            None => Verdict::OtherExtension,
        }
    }

    fn is_in_place(&self) -> bool {
        Identity::of(&self.directory).is_ok_and(|identity| identity == self.identity)
    }
}

/// Windows also reports the directory around every file that comes or goes, even around an ignored
/// one. The file itself has an event of its own.
#[cfg(windows)]
fn is_echo_of_an_entry(event: &Event) -> bool {
    matches!(event.kind, EventKind::Modify(ModifyKind::Any)) && event.paths.iter().all(|path| path.is_dir())
}

/// A file has a second name if only the case differs on a file system that ignores it.
fn is_same_file(path: &Path, other: &Path) -> bool {
    let id_of = |path: &Path| file_facts::id_of_entry(path).ok();
    id_of(path).is_some_and(|id| Some(id) == id_of(other))
}

impl Identity {
    fn of(path: &Path) -> io::Result<Self> {
        Ok(Self { id: file_facts::id_of_target(path)?, created: path.metadata()?.created().ok() })
    }
}
