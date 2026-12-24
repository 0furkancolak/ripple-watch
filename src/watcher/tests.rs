use std::fs;

use notify::event::{AccessKind, CreateKind, Flag, ModifyKind};
use tempfile::TempDir;

use super::*;

fn watch(directory: &TempDir, names: &[&str]) -> FileWatcher {
    let paths: Vec<PathBuf> = names.iter().map(|name| directory.path().join(name)).collect();
    FileWatcher::start(&paths, &[], |_| {}).unwrap()
}

fn event_for(kind: EventKind, directory: &TempDir, name: &str) -> Event {
    let path = directory.path().canonicalize().unwrap().join(name);
    Event::new(kind).add_path(path)
}

#[test]
fn reads_are_not_changes() {
    let directory = tempfile::tempdir().unwrap();
    let mut watcher = watch(&directory, &["."]);

    let read = event_for(EventKind::Access(AccessKind::Any), &directory, "a");
    let write = event_for(EventKind::Modify(ModifyKind::Any), &directory, "a");
    assert_eq!(watcher.process(&read).unwrap(), None);
    assert!(matches!(watcher.process(&write).unwrap(), Some(Change::Path(_))));
}

#[test]
fn dropped_events_count_as_a_change() {
    let directory = tempfile::tempdir().unwrap();
    let mut watcher = watch(&directory, &["."]);

    let overflow = Event::new(EventKind::Other).set_flag(Flag::Rescan);
    assert_eq!(watcher.process(&overflow).unwrap(), Some(Change::Unknown));
}

#[test]
fn neighbours_of_a_watched_file_do_not_matter() {
    let directory = tempfile::tempdir().unwrap();
    fs::write(directory.path().join("a"), "").unwrap();
    let mut watcher = watch(&directory, &["a"]);

    let created = EventKind::Create(CreateKind::File);
    let neighbour = event_for(created, &directory, "b");
    let watched = event_for(created, &directory, "a");
    assert_eq!(watcher.process(&neighbour).unwrap(), None);
    assert!(watcher.process(&watched).unwrap().is_some());
}

#[test]
fn a_missing_path_is_an_error() {
    let directory = tempfile::tempdir().unwrap();
    let missing = directory.path().join("missing");
    let error = FileWatcher::start(&[missing], &[], |_| {}).err().unwrap();
    assert!(error.to_string().contains("cannot watch"));
}
