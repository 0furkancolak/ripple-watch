use std::fs;

use tempfile::TempDir;

use super::*;

struct Tree {
    directory: TempDir,
}

impl Tree {
    fn new(files: &[(&str, &str)]) -> Self {
        let tree = Self { directory: tempfile::tempdir().unwrap() };
        for (name, content) in files {
            tree.write(name, content);
        }
        tree
    }

    fn write(&self, name: &str, content: &str) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn path(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }

    fn rules(&self, watched: &str, patterns: &[&str]) -> IgnoreRules {
        let patterns: Vec<String> = patterns.iter().map(|pattern| pattern.to_string()).collect();
        let extra = compile_patterns(&patterns, self.directory.path()).unwrap();
        IgnoreRules::new(self.path(watched), extra)
    }
}

#[test]
fn everything_below_an_ignored_directory_is_ignored() {
    let tree = Tree::new(&[(".gitignore", "target/\n"), ("target/debug/app", "")]);
    let mut rules = tree.rules("", &[]);

    assert!(rules.is_ignored(&tree.path("target/debug/app")));
    assert!(!rules.is_ignored(&tree.path("src/main.rs")));
}

#[test]
fn a_deleted_directory_still_matches_a_directory_pattern() {
    let tree = Tree::new(&[(".gitignore", "target/\n")]);
    assert!(tree.rules("", &[]).is_ignored(&tree.path("target")));
}

#[test]
fn nested_files_override_their_parents() {
    let tree = Tree::new(&[
        (".gitignore", "*.log\n"),
        ("keep/.gitignore", "!*.log\n"),
        ("keep/a.log", ""),
        ("other/a.log", ""),
    ]);
    let mut rules = tree.rules("", &[]);

    assert!(!rules.is_ignored(&tree.path("keep/a.log")));
    assert!(rules.is_ignored(&tree.path("other/a.log")));
}

#[test]
fn rules_above_the_watched_directory_apply_inside_a_repository() {
    let tree = Tree::new(&[
        (".git/info/exclude", "private.txt\n"),
        (".gitignore", "/src/generated.rs\n"),
        ("src/generated.rs", ""),
        ("src/private.txt", ""),
    ]);
    let mut rules = tree.rules("src", &[]);

    assert!(rules.is_ignored(&tree.path("src/generated.rs")));
    assert!(rules.is_ignored(&tree.path("src/private.txt")));
}

#[test]
fn an_explicitly_watched_directory_is_never_ignored() {
    let tree = Tree::new(&[(".git/HEAD", ""), (".gitignore", "out/\n"), ("out/a", "")]);

    assert!(tree.rules("", &[]).is_ignored(&tree.path("out/a")));
    assert!(!tree.rules("out", &[]).is_ignored(&tree.path("out/a")));
}

#[test]
fn git_internals_are_always_ignored() {
    let tree = Tree::new(&[(".git/index", "")]);
    let mut rules = tree.rules("", &["!.git"]);
    assert!(rules.is_ignored(&tree.path(".git/index")));
}

#[test]
fn command_line_patterns_come_before_ignore_files() {
    let tree = Tree::new(&[(".gitignore", "a.log\n"), ("a.log", ""), ("b.tmp", "")]);
    let mut rules = tree.rules("", &["*.tmp", "!a.log"]);

    assert!(rules.is_ignored(&tree.path("b.tmp")));
    assert!(!rules.is_ignored(&tree.path("a.log")));
}

#[test]
fn edited_ignore_files_apply_immediately() {
    let tree = Tree::new(&[(".gitignore", "one\n"), ("two", "")]);
    let mut rules = tree.rules("", &[]);
    assert!(!rules.is_ignored(&tree.path("two")));

    tree.write(".gitignore", "one\ntwo\n");
    assert!(rules.is_ignored(&tree.path("two")));

    fs::remove_file(tree.path(".gitignore")).unwrap();
    assert!(!rules.is_ignored(&tree.path("two")));
}

#[test]
fn a_broken_line_does_not_disable_the_others() {
    let tree = Tree::new(&[(".gitignore", "a{b\n*.log\n"), ("a.log", "")]);
    assert!(tree.rules("", &[]).is_ignored(&tree.path("a.log")));
}

#[test]
fn a_broken_command_line_pattern_is_an_error() {
    let patterns = ["a{b".to_string()];
    assert!(compile_patterns(&patterns, Path::new("/")).is_err());
}

#[test]
fn paths_outside_the_watched_directory_are_ignored() {
    let tree = Tree::new(&[("src/a", ""), ("b", "")]);
    assert!(tree.rules("src", &[]).is_ignored(&tree.path("b")));
}

#[test]
fn only_the_lines_that_are_not_utf8_are_skipped() {
    let tree = Tree::new(&[("a.log", ""), ("b.tmp", "")]);
    let latin1 = b"\xef\xbb\xbf*.log\r\n# caf\xe9\ncaf\xe9\n*.tmp\n";
    fs::write(tree.path(".gitignore"), latin1).unwrap();
    let mut rules = tree.rules("", &[]);

    assert!(rules.is_ignored(&tree.path("a.log")));
    assert!(rules.is_ignored(&tree.path("b.tmp")));
    assert!(!rules.is_ignored(&tree.path("c.txt")));
}

#[test]
fn default_patterns_leave_ordinary_files_alone() {
    let tree = Tree::new(&[]);
    let mut rules = tree.rules("", &DEFAULT_PATTERNS);

    for name in ["a.swp", ".config.swf", "49130", "a~b", "#notes", "notes#", ".env", ".swift"] {
        assert!(!rules.is_ignored(&tree.path(name)), "{name}");
    }
}

#[test]
fn the_case_of_names_counts_as_much_as_it_does_for_git() {
    let files = [(".gitignore", "Build/\n"), ("build/app", "")];
    let case_ignored = Tree::new(&[files[0], files[1], (".git/config", "[core]\n\tignorecase = true\n")]);
    assert!(case_ignored.rules("", &[]).is_ignored(&case_ignored.path("build/app")));

    let case_respected = Tree::new(&[files[0], files[1], (".git/config", "[core]\n\tbare = false\n")]);
    assert!(!case_respected.rules("", &[]).is_ignored(&case_respected.path("build/app")));
}
