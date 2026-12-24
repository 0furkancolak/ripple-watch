use std::fs;

use super::*;

const WINDOW: Duration = Duration::from_secs(20);

/// Keeps the timestamps of earlier changes clearly before the mark.
fn place_mark_after_a_pause() -> StartMark {
    thread::sleep(TIMESTAMP_LAG);
    StartMark::place(WINDOW)
}

#[test]
fn changes_before_the_mark_are_recognised_however_late_they_are_reported() {
    let directory = tempfile::tempdir().unwrap();
    let written = directory.path().join("written");
    let removed = directory.path().join("removed/nested/file");
    fs::write(&written, "").unwrap();
    fs::create_dir_all(&removed).unwrap();
    fs::remove_dir_all(directory.path().join("removed")).unwrap();
    let mark = place_mark_after_a_pause();

    assert!(mark.is_later_than_change_of(&written));
    assert!(mark.is_later_than_change_of(&removed));
}

#[test]
fn every_kind_of_change_right_after_the_mark_counts() {
    let directory = tempfile::tempdir().unwrap();
    let path = |name: &str| directory.path().join(name);
    for name in ["written", "removed", "moved"] {
        fs::write(path(name), "").unwrap();
    }
    let mark = place_mark_after_a_pause();

    fs::write(path("written"), "new").unwrap();
    fs::remove_file(path("removed")).unwrap();
    fs::rename(path("moved"), path("target")).unwrap();
    for name in ["written", "removed", "moved", "target"] {
        assert!(!mark.is_later_than_change_of(&path(name)), "{name}");
    }
}

#[test]
fn events_are_trusted_once_the_window_is_over() {
    let directory = tempfile::tempdir().unwrap();
    let mut mark = place_mark_after_a_pause();
    mark.trusted_from = Instant::now();
    assert!(!mark.is_later_than_change_of(directory.path()));
}
