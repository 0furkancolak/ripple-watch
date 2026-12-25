//! Decides whether a changed path is ignored, following git's precedence rules.

use std::collections::HashMap;
use std::fmt::Display;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ignore::Match;
use ignore::gitignore::{self, Gitignore, GitignoreBuilder};

use crate::report;

#[cfg(test)]
mod tests;

/// Files that editors and Finder create next to the ones being worked on.
pub const DEFAULT_PATTERNS: [&str; 9] = [
    // vim swap files, and the file it creates to test whether a directory is writable
    ".*.sw[l-px]",
    ".sw[l-px]",
    // vim creates these briefly to find out whether the file system shortens names
    ".*.swpx",
    ".swpx",
    "4913",
    // backups of vim, emacs and others
    "*~",
    // emacs locks and automatic saves
    ".#*",
    r"\#*#",
    ".DS_Store",
];

const GIT_DIRECTORY: &str = ".git";
pub const IGNORE_FILE: &str = ".gitignore";
const EXCLUDE_FILE: &str = ".git/info/exclude";
const CONFIG_FILE: &str = ".git/config";
/// Git sets it in new repositories on file systems that ignore the case, the usual kind on macOS.
const IGNORE_CASE_KEY: &str = "ignorecase";
const BYTE_ORDER_MARK: &[u8] = b"\xef\xbb\xbf";

pub struct IgnoreRules {
    /// Explicitly watched directory. Rules never ignore it, only what is below it.
    watched: PathBuf,
    /// Repository root, or the watched directory outside a repository.
    top: PathBuf,
    case: Case,
    extra: Gitignore,
    /// The user's `core.excludesFile`.
    global_file: Option<PathBuf>,
    files: HashMap<PathBuf, LoadedFile>,
}

/// Why a path does not count.
pub enum Reason {
    /// Not below the watched directory.
    Outside,
    GitDirectory(PathBuf),
    Pattern {
        /// The ignored path itself, or the ignored directory around it.
        path: PathBuf,
        pattern: String,
        /// `None` for default patterns and those given by the user.
        file: Option<PathBuf>,
    },
}

type PatternWithFile = (String, Option<PathBuf>);

struct LoadedFile {
    version: Option<FileVersion>,
    rules: Gitignore,
}

#[derive(Clone, Copy, PartialEq)]
struct FileVersion {
    modified: SystemTime,
    length: u64,
}

/// Whether git tells `Build` from `build` in this repository.
#[derive(Clone, Copy, PartialEq)]
enum Case {
    Respected,
    Ignored,
}

#[derive(Clone, Copy, PartialEq)]
enum PathKind {
    Directory,
    Other,
}

impl IgnoreRules {
    pub fn new(watched: PathBuf, extra: Gitignore) -> Self {
        let top = watched
            .ancestors()
            .find(|directory| directory.join(GIT_DIRECTORY).exists())
            .unwrap_or(&watched)
            .to_path_buf();
        Self {
            watched,
            case: Case::in_repository(&top),
            top,
            extra,
            global_file: gitignore::gitconfig_excludes_path(),
            files: HashMap::new(),
        }
    }

    pub fn is_ignored(&mut self, path: &Path) -> bool {
        self.reason_against(path).is_some()
    }

    /// Like git, an ignored directory hides everything below it, so each level is checked in turn.
    pub fn reason_against(&mut self, path: &Path) -> Option<Reason> {
        let Ok(below_watched) = path.strip_prefix(&self.watched) else {
            return Some(Reason::Outside);
        };
        let mut current = self.watched.clone();
        let mut components = below_watched.components().peekable();
        while let Some(component) = components.next() {
            current.push(component);
            if component.as_os_str() == GIT_DIRECTORY {
                return Some(Reason::GitDirectory(current));
            }
            let pattern = match components.peek() {
                Some(_) => self.pattern_against(&current, PathKind::Directory),
                None => self.pattern_against_changed_path(&current),
            };
            if let Some((pattern, file)) = pattern {
                return Some(Reason::Pattern { path: current, pattern, file });
            }
        }
        None
    }

    fn pattern_against_changed_path(&mut self, path: &Path) -> Option<PatternWithFile> {
        match path.symlink_metadata() {
            Ok(metadata) if metadata.is_dir() => self.pattern_against(path, PathKind::Directory),
            Ok(_) => self.pattern_against(path, PathKind::Other),
            // A deleted path may have been either, and `target/` must still cover a deleted target.
            Err(_) => self
                .pattern_against(path, PathKind::Directory)
                .or_else(|| self.pattern_against(path, PathKind::Other)),
        }
    }

    fn pattern_against(&mut self, path: &Path, kind: PathKind) -> Option<PatternWithFile> {
        let is_directory = kind == PathKind::Directory;
        match self.extra.matched(path, is_directory) {
            Match::None => {}
            Match::Ignore(glob) => return Some((glob.original().to_string(), None)),
            Match::Whitelist(_) => return None,
        }
        for (rule_file, base) in self.rule_files_for(path) {
            match self.load(&rule_file, &base).matched(path, is_directory) {
                Match::None => {}
                Match::Ignore(glob) => return Some((glob.original().to_string(), Some(rule_file))),
                Match::Whitelist(_) => return None,
            }
        }
        None
    }

    /// Rule files that apply to `path` with the directory their patterns are relative to,
    /// strongest first.
    fn rule_files_for(&self, path: &Path) -> Vec<(PathBuf, PathBuf)> {
        path.ancestors()
            .skip(1)
            .take_while(|directory| directory.starts_with(&self.top))
            .map(|directory| (directory.join(IGNORE_FILE), directory.to_path_buf()))
            .chain([(self.top.join(EXCLUDE_FILE), self.top.clone())])
            .chain(self.global_file.iter().map(|file| (file.clone(), self.top.clone())))
            .collect()
    }

    /// Rereads the file only when it changed, so edits apply without a restart.
    fn load(&mut self, rule_file: &Path, base: &Path) -> &Gitignore {
        let version = file_version(rule_file);
        let is_current = self.files.get(rule_file).is_some_and(|loaded| loaded.version == version);
        if !is_current {
            let rules = match version {
                Some(_) => read_rules(rule_file, base, self.case),
                None => Gitignore::empty(),
            };
            self.files.insert(rule_file.to_path_buf(), LoadedFile { version, rules });
        }
        &self.files[rule_file].rules
    }
}

impl Case {
    fn in_repository(top: &Path) -> Self {
        let config = fs::read_to_string(top.join(CONFIG_FILE)).unwrap_or_default();
        if config.lines().any(ignores_case) { Self::Ignored } else { Self::Respected }
    }
}

fn ignores_case(config_line: &str) -> bool {
    config_line.split_once('=').is_some_and(|(key, value)| {
        key.trim().eq_ignore_ascii_case(IGNORE_CASE_KEY) && value.trim().eq_ignore_ascii_case("true")
    })
}

/// Compiles the patterns given on the command line, relative to `base`.
pub fn compile_patterns(patterns: &[String], base: &Path) -> Result<Gitignore, ignore::Error> {
    let mut builder = GitignoreBuilder::new(base);
    for pattern in patterns {
        builder.add_line(None, pattern)?;
    }
    builder.build()
}

fn file_version(path: &Path) -> Option<FileVersion> {
    let metadata = path.metadata().ok().filter(|metadata| metadata.is_file())?;
    Some(FileVersion { modified: metadata.modified().ok()?, length: metadata.len() })
}

/// Broken lines are reported and skipped, the remaining rules still apply.
fn read_rules(rule_file: &Path, base: &Path, case: Case) -> Gitignore {
    let mut builder = GitignoreBuilder::new(base);
    if let Err(problem) = builder.case_insensitive(case == Case::Ignored) {
        warn_about(rule_file, &problem);
    }
    let content = fs::read(rule_file).unwrap_or_else(|problem| {
        warn_about(rule_file, &problem);
        Vec::new()
    });
    let content = content.strip_prefix(BYTE_ORDER_MARK).unwrap_or(&content);
    for (index, line) in content.split(|byte| *byte == b'\n').enumerate() {
        if let Err(problem) = add_rule(&mut builder, line) {
            warn_about(rule_file, &format!("line {}: {problem}", index + 1));
        }
    }
    builder.build().unwrap_or_else(|problem| {
        warn_about(rule_file, &problem);
        Gitignore::empty()
    })
}

fn add_rule(builder: &mut GitignoreBuilder, line: &[u8]) -> Result<(), String> {
    if line.starts_with(b"#") {
        return Ok(());
    }
    let line = str::from_utf8(line).map_err(|_| "not valid UTF-8")?;
    let line = line.strip_suffix('\r').unwrap_or(line);
    builder.add_line(None, line).map(|_| ()).map_err(|problem| problem.to_string())
}

fn warn_about(rule_file: &Path, problem: &impl Display) {
    report::warning(&format!("{}: {problem}", rule_file.display()));
}
