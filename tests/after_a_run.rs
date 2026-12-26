//! What happens once the command has ended.

mod support;

use std::time::Duration;

use support::{Fixture, is_running};

#[cfg(target_os = "macos")]
const NOTIFIER: &str = "osascript";
#[cfg(all(unix, not(target_os = "macos")))]
const NOTIFIER: &str = "notify-send";

#[test]
fn hooks_follow_success_and_failure() {
    let fixture = Fixture::new();
    let on_success = fixture.hook("echo \"ok $RIPPLE_WATCH_EXIT_CODE\" >> $LOG");
    let on_failure =
        fixture.hook("echo \"failed $RIPPLE_WATCH_EXIT_CODE $RIPPLE_WATCH_CHANGED_PATHS\" >> $LOG");
    let options = ["--on-success", &on_success, "--on-failure", &on_failure];
    let watch = fixture.watch(&options, &["sh", "-c", "test ! -e broken || exit 3"]);
    assert_eq!(fixture.wait_for_runs(1), ["ok 0"]);
    fixture.write("broken", "");
    let path = fixture.path("broken");
    assert_eq!(fixture.wait_for_runs(2)[1], format!("failed 3 {}", path.display()));
    assert!(!watch.output().contains("$RIPPLE_WATCH"));
}

#[test]
fn a_missing_program_and_a_timeout_count_as_failures() {
    let fixture = Fixture::new();
    let hook = fixture.hook("echo $RIPPLE_WATCH_EXIT_CODE >> $LOG");
    let _missing = fixture.watch(&["--on-failure", &hook], &["./missing"]);
    assert_eq!(fixture.wait_for_runs(1), ["127"]);
    let _slow = fixture.watch(&["--timeout", "100", "--on-failure", &hook], &["sleep", "60"]);
    assert_eq!(fixture.wait_for_runs(2)[1], "124");
}

#[test]
fn a_change_stops_a_running_hook_with_its_children() {
    let fixture = Fixture::new();
    let hook = fixture.hook("sleep 60 & echo $! >> $LOG; wait");
    let mut watch = fixture.watch(&["--on-success", &hook], &["true"]);
    fixture.wait_for_runs(1);
    fixture.write("a", "");
    let children = fixture.wait_for_runs(2);
    assert!(!is_running(&children[0]) && is_running(&children[1]));
    watch.interrupt(support::SIGTERM);
    assert!(!is_running(&children[1]));
}

#[test]
fn a_hook_belongs_to_the_run() {
    let fixture = Fixture::new();
    let hook = fixture.hook("sleep 0.4; echo hook >> $LOG");
    let command = fixture.script("echo run >> $LOG");
    let _watch = fixture.watch(&["--on-busy", "queue", "--on-success", &hook], &["sh", "-c", &command]);
    fixture.wait_for_runs(1);
    std::thread::sleep(Duration::from_millis(150));
    fixture.write("a", "");
    assert_eq!(fixture.wait_for_runs(4), ["run", "hook", "run", "hook"]);
}

#[test]
fn a_hook_that_changes_a_watched_file_is_slowed_down() {
    let fixture = Fixture::new();
    let command = fixture.script("echo run >> $LOG");
    let watch = fixture.watch(&["--on-success", &fixture.hook("date +%N > state")], &["sh", "-c", &command]);
    watch.wait_for_output("on every run");
    assert!(fixture.runs().len() <= 10);
}

#[test]
fn quiet_shows_the_output_of_failures_only() {
    let fixture = Fixture::new();
    let script = "echo out; echo err >&2; test ! -e broken";
    let watch = fixture.watch(&["--quiet"], &["sh", "-c", script]);
    watch.wait_for_output("command ended");
    assert!(!watch.output().contains("out\n"));
    fixture.write("broken", "");
    watch.wait_for_output("out\nerr\n[ripple-watch] command ended: exit status: 1");
}

#[test]
fn quiet_keeps_only_the_end_of_a_long_output() {
    let fixture = Fixture::new();
    let script = "yes 0123456789 | head -c 5000000; echo last line; exit 1";
    let watch = fixture.watch(&["--quiet"], &["sh", "-c", script]);
    watch.wait_for_output("last line\n");
    let length = watch.output().len();
    assert!((1_000_000..3_000_000).contains(&length), "{length}");
}

#[cfg(unix)]
#[test]
fn notifications_announce_failures_and_the_recovery() {
    let fixture = Fixture::new();
    let programs = tempfile::tempdir().unwrap();
    fixture.write_executable(
        NOTIFIER,
        &fixture.script("#!/bin/sh\nfor text; do :; done\necho \"$text\" >> $LOG\n"),
    );
    std::fs::rename(fixture.path(NOTIFIER), programs.path().join(NOTIFIER)).unwrap();
    let command = ["sh", "-c", "test ! -e broken", "made-up-secret"];
    let watch = fixture.watch_with_programs(programs.path(), &["--notify", "--on-busy", "queue"], &command);

    watch.wait_for_output("command ended");
    fixture.write("broken", "");
    assert_eq!(fixture.wait_for_runs(1), ["sh failed: exit status: 1"]);
    std::fs::remove_file(fixture.path("broken")).unwrap();
    assert_eq!(fixture.wait_for_runs(2)[1], "sh works again");
}

#[cfg(unix)]
#[test]
fn a_missing_notifier_is_only_a_warning() {
    let fixture = Fixture::new();
    let nothing = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink("/bin/sh", nothing.path().join("sh")).unwrap();
    let options = ["--notify"];
    let watch = fixture.watch_with_only_programs(nothing.path(), &options, &["sh", "-c", "exit 1"]);
    watch.wait_for_output("cannot show a notification");
    watch.wait_for_output("command ended");
}
