use super::*;

fn snapshot(files: &[(&str, u64)], unreadable: &[&str]) -> Snapshot {
    let state = |length| State::File { modified: (0, 0), changed: (0, 0), length, inode: 1 };
    Snapshot {
        states: files.iter().map(|(path, length)| (path.into(), state(*length))).collect(),
        unreadable: unreadable.iter().map(Into::into).collect(),
    }
}

fn scanner(files: &[(&str, u64)]) -> Scanner {
    Scanner::new(Duration::ZERO, || snapshot(files, &[]))
}

#[test]
fn every_difference_is_found_once() {
    let mut scanner = scanner(&[("/same", 1), ("/changed", 1), ("/removed", 1)]);
    let now = || snapshot(&[("/same", 1), ("/changed", 2), ("/new", 1)], &[]);
    let (mut changed, _) = scanner.scan(now);
    changed.sort();
    assert_eq!(changed, ["/changed", "/new", "/removed"].map(PathBuf::from));
    assert!(scanner.scan(now).0.is_empty());
}

#[test]
fn unreadable_directories_keep_their_files() {
    let mut scanner = scanner(&[("/a/1", 1), ("/b/1", 1)]);
    assert_eq!(scanner.scan(|| snapshot(&[], &["/a"])).0, [PathBuf::from("/b/1")]);
    assert_eq!(scanner.scan(|| snapshot(&[("/a/1", 2)], &[])).0, [PathBuf::from("/a/1")]);
}
