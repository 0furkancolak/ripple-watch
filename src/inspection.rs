//! Answers questions about the rules without running anything.

use std::error::Error;
use std::ffi::OsString;
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use crate::ignore_rules::{DEFAULT_PATTERNS, Reason};
use crate::rule::{Plan, Rule};
use crate::watcher::{self, FileWatcher, Selection, Verdict};

const EXIT_WATCHED: u8 = 0;
/// As with `git check-ignore`, scripts can tell the answers apart.
const EXIT_NOT_WATCHED: u8 = 1;

/// Prints the watched files, one per line.
pub fn list(plan: &Plan) -> Result<u8, Box<dyn Error>> {
    let mut output = Vec::new();
    for rule in &plan.rules {
        let (selection, mut watcher) = open(rule)?;
        for file in watcher.files() {
            output.extend_from_slice(prefix(plan, rule).as_bytes());
            output.extend_from_slice(shorten(&file, selection.base()).as_os_str().as_bytes());
            output.push(b'\n');
        }
    }
    print(&output);
    Ok(EXIT_WATCHED)
}

/// Prints for every rule whether the path counts.
pub fn explain(plan: &Plan, path: &Path) -> Result<u8, Box<dyn Error>> {
    let mut exit_code = EXIT_NOT_WATCHED;
    let mut output = String::new();
    for rule in &plan.rules {
        let (selection, mut watcher) = open(rule)?;
        let verdict = watcher.explain(&resolve(&selection.base().join(path)));
        if matches!(verdict, Verdict::Watched) {
            exit_code = EXIT_WATCHED;
        }
        let answer = describe(&verdict, rule, selection.base());
        output += &format!("{}{}: {answer}\n", prefix(plan, rule), path.display());
    }
    print(output.as_bytes());
    Ok(exit_code)
}

fn open(rule: &Rule) -> Result<(Selection, FileWatcher), Box<dyn Error>> {
    let selection = Selection::new(rule)?;
    let watcher = FileWatcher::start(&selection, watcher::silent_backend())?;
    Ok((selection, watcher))
}

fn describe(verdict: &Verdict, rule: &Rule, base: &Path) -> String {
    let shorten = |path: &Path| shorten(path, base).display().to_string();
    match verdict {
        Verdict::Watched => "watched".into(),
        Verdict::OtherExtension => format!("the extension is not one of {}", rule.extensions.join(", ")),
        Verdict::Ignored(Reason::Outside) => "not below a watched path".into(),
        Verdict::Ignored(Reason::GitDirectory(path)) => format!("ignored, {} belongs to git", shorten(path)),
        Verdict::Ignored(Reason::Pattern { path, pattern, file }) => {
            let source = match file {
                Some(file) => format!("in {}", file.display()),
                None if rule.ignore_patterns.contains(pattern) => "of the patterns given with -i".into(),
                None if DEFAULT_PATTERNS.contains(&pattern.as_str()) => "of the default patterns".into(),
                None => String::new(),
            };
            format!("ignored, {} matches {pattern:?} {source}", shorten(path))
        }
    }
}

fn prefix(plan: &Plan, rule: &Rule) -> String {
    match &rule.name {
        Some(name) if plan.rules.len() > 1 => format!("{name} | "),
        _ => String::new(),
    }
}

fn shorten<'a>(path: &'a Path, base: &Path) -> &'a Path {
    path.strip_prefix(base).unwrap_or(path)
}

/// Resolves links in the directories around the path, which does not have to exist.
fn resolve(path: &Path) -> PathBuf {
    let mut missing: Vec<OsString> = Vec::new();
    for ancestor in path.ancestors() {
        let (Some(parent), Some(name)) = (ancestor.parent(), ancestor.file_name()) else {
            // Ends in `..` or is the root directory.
            let resolved = ancestor.canonicalize().unwrap_or_else(|_| ancestor.to_path_buf());
            return missing.iter().rev().fold(resolved, |path, name| path.join(name));
        };
        missing.push(name.to_os_string());
        if let Ok(resolved) = parent.canonicalize() {
            return missing.iter().rev().fold(resolved, |path, name| path.join(name));
        }
    }
    path.to_path_buf()
}

fn print(output: &[u8]) {
    // The reader may have seen enough, as in `ripple-watch --list | head`.
    let _ = io::stdout().write_all(output);
}
