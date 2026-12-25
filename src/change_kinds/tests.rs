use std::fs;

use tempfile::TempDir;

use super::*;

struct Example {
    directory: TempDir,
    filter: KindFilter,
}

impl Example {
    /// Knows the files `old` and `dir/a`, which exist.
    fn new(accepted: &[ChangeKind]) -> Self {
        let directory = tempfile::tempdir().unwrap();
        fs::create_dir(directory.path().join("dir")).unwrap();
        let known: BTreeSet<PathBuf> =
            ["old", "dir/a", "dir-b"].iter().map(|name| directory.path().join(name)).collect();
        known.iter().for_each(|path| fs::write(path, "").unwrap());
        Self { filter: KindFilter::new(accepted, known), directory }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }

    fn judge(&mut self, names: &[&str]) -> Vec<PathBuf> {
        names.iter().for_each(|name| self.filter.note(self.path(name)));
        match self.filter.settle(|| panic!("nothing was missed")) {
            Judged::Files(files) => files,
            other => panic!("unexpected {other:?}"),
        }
    }
}

#[test]
fn a_file_is_created_once_and_changed_afterwards() {
    let mut example = Example::new(&[ChangeKind::Create]);
    fs::write(example.path("new"), "").unwrap();
    assert_eq!(example.judge(&["new", "old", "gone"]), [example.path("new")]);
    assert!(example.judge(&["new"]).is_empty());
}

#[test]
fn a_directory_that_is_gone_removes_its_files_only() {
    let mut example = Example::new(&[ChangeKind::Remove]);
    fs::remove_dir_all(example.path("dir")).unwrap();
    assert_eq!(example.judge(&["dir"]), [example.path("dir/a")]);
    assert!(example.judge(&["dir", "dir/a"]).is_empty());
}

#[test]
fn absorbed_changes_are_known_but_not_reported() {
    let mut example = Example::new(&[ChangeKind::Create]);
    fs::write(example.path("new"), "").unwrap();
    example.filter.absorb(&example.path("new"));
    assert!(example.judge(&["new"]).is_empty());
}

#[test]
fn missed_changes_count_and_start_over() {
    let mut example = Example::new(&[ChangeKind::Create]);
    let file = example.path("old");
    example.filter.note_unknown();
    let known = BTreeSet::new();
    assert_eq!(example.filter.settle(|| known), Judged::Unknown(Vec::new()));
    assert_eq!(example.judge(&["old"]), [file]);
}
