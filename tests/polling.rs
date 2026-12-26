//! Watching by looking at the files again and again.

mod support;

use std::fs;

use support::{Fixture, is_running};

const POLL: [&str; 4] = ["--poll", "50", "--debounce", "20"];

#[test]
fn polling_notices_every_kind_of_change() {
    let fixture = Fixture::new();
    fixture.write(".gitignore", "target/\n");
    fixture.write("src/a.txt", "");
    let watch = fixture.watch_and_log_runs(&POLL);
    fixture.wait_for_runs(1);
    #[cfg(target_os = "linux")]
    assert_eq!(watch.registered_directories(), 0);

    fixture.write("src/a.txt", "1");
    fixture.wait_for_runs(2);
    fixture.write("new/deep/b.txt", "");
    fixture.wait_for_runs(3);
    fs::rename(fixture.path("new/deep"), fixture.path("moved")).unwrap();
    fixture.wait_for_runs(4);
    fs::remove_file(fixture.path("src/a.txt")).unwrap();
    fixture.wait_for_runs(5);
    fixture.write("target/x", "");
    fixture.assert_no_more_runs(5);
    watch.wait_for_output("changed ");
}

#[test]
fn polling_follows_a_single_file() {
    let fixture = Fixture::new();
    fixture.write("a", "");
    let _watch = fixture.watch_and_log_runs(&[&POLL[..], &["-w", "a"]].concat());
    fixture.wait_for_runs(1);
    fixture.write("draft", "new");
    fixture.assert_no_more_runs(1);
    fs::rename(fixture.path("draft"), fixture.path("a")).unwrap();
    fixture.wait_for_runs(2);
}

#[test]
fn polling_stops_the_previous_run_and_loses_no_change() {
    let fixture = Fixture::new();
    fixture.write("value", "0");
    let script = fixture.script("sleep 60 & echo \"$! $(cat value)\" >> $LOG; wait");
    let _watch = fixture.watch(&POLL, &["sh", "-c", &script]);
    fixture.wait_for_runs(1);
    for value in 1..=5 {
        fixture.write("value", &value.to_string());
        fixture.wait_for_run_containing(&format!(" {value}"));
    }
    let runs = fixture.runs();
    let is_latest_alone = runs.iter().rev().skip(1).all(|run| !is_running(run.split(' ').next().unwrap()));
    assert!(is_latest_alone);
}

#[cfg(unix)]
#[test]
fn files_written_while_stopping_do_not_restart_a_polled_command() {
    let fixture = Fixture::new();
    let script = fixture.script("trap 'date +%N > state; exit' TERM; echo run >> $LOG; sleep 60 & wait");
    let _watch = fixture.watch(&POLL, &["sh", "-c", &script]);
    fixture.wait_for_runs(1);
    fixture.write("a", "");
    fixture.wait_for_runs(2);
    fixture.assert_no_more_runs(2);
}

#[test]
fn a_polled_loop_is_slowed_down() {
    let fixture = Fixture::new();
    let script = fixture.script("echo run >> $LOG; date +%N > state");
    let watch = fixture.watch(&POLL, &["sh", "-c", &script]);
    watch.wait_for_output("on every run");
    assert!(fixture.runs().len() <= 10);
}

#[test]
fn a_polled_directory_may_come_back() {
    let fixture = Fixture::new();
    fixture.write("src/a", "");
    let watch = fixture.watch_and_log_runs(&[&POLL[..], &["-w", "src", "--wait-for-removed"]].concat());
    fixture.wait_for_runs(1);
    fs::remove_dir_all(fixture.path("src")).unwrap();
    watch.wait_for_output("waiting for it to come back");
    fixture.write("src/a", "");
    watch.wait_for_output("is back");
    fixture.wait_for_runs(2);
}
