use super::*;

fn collect(paths: &[&str]) -> ChangedPaths {
    let mut changed = ChangedPaths::default();
    paths.iter().for_each(|path| changed.add(path.into()));
    changed
}

fn list(changed: &ChangedPaths) -> String {
    let [(_, paths), _] = changed.to_environment();
    paths.unwrap().into_string().unwrap()
}

fn is_marked_truncated(changed: &ChangedPaths) -> bool {
    let [_, (_, truncated)] = changed.to_environment();
    truncated.is_some()
}

#[test]
fn every_path_gets_one_line() {
    let changed = collect(&["/b", "/a c", "/b"]);
    assert_eq!(list(&changed), "/a c\n/b");
    assert!(!is_marked_truncated(&changed));
}

#[test]
fn both_variables_are_covered_even_without_changes() {
    let environment = ChangedPaths::default().to_environment();
    assert_eq!(environment, [(PATHS_VARIABLE, Some("".into())), (TRUNCATED_VARIABLE, None)]);
}

#[test]
fn the_size_is_limited() {
    let mut changed = ChangedPaths::default();
    for number in 0..10_000 {
        changed.add(format!("/some/directory/{number}").into());
    }
    assert!(list(&changed).len() <= MAX_BYTES);
    assert!(is_marked_truncated(&changed));
}

#[test]
fn paths_that_would_break_the_list_are_left_out() {
    let changed = collect(&["/a\n/b", "/c"]);
    assert_eq!(list(&changed), "/c");
    assert!(is_marked_truncated(&changed));
}

#[test]
fn merging_keeps_paths_and_the_mark() {
    let mut changed = collect(&["/a"]);
    let mut other = collect(&["/a", "/b"]);
    other.mark_incomplete();
    changed.merge(other);
    assert_eq!(list(&changed), "/a\n/b");
    assert!(is_marked_truncated(&changed));
}
