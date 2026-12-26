//! Keys and the summary. The console of Windows has its own tests in `windows.rs`.
#![cfg(unix)]

mod support;

use std::time::Duration;

use support::{Fixture, Terminal, is_running};

fn start(fixture: &Fixture, options: &[&str]) -> Terminal {
    let script = fixture.script("echo run >> $LOG");
    let terminal = fixture.watch_in_terminal(options, &["sh", "-c", &script]);
    terminal.watch.wait_for_output("command ended");
    terminal
}

#[test]
fn p_holds_changes_back_until_it_is_pressed_again() {
    let fixture = Fixture::new();
    let mut terminal = start(&fixture, &[]);
    terminal.type_text("p");
    terminal.watch.wait_for_output("paused");
    fixture.write("a", "");
    fixture.assert_no_more_runs(1);
    terminal.type_text("\n");
    fixture.wait_for_runs(2);
    fixture.write("a", "new");
    fixture.assert_no_more_runs(2);
    terminal.type_text("p");
    fixture.wait_for_runs(3);
    fixture.assert_no_more_runs(3);
}

#[test]
fn resuming_without_changes_does_not_run() {
    let fixture = Fixture::new();
    let mut terminal = start(&fixture, &[]);
    terminal.type_text("pp");
    terminal.watch.wait_for_output("watching again");
    fixture.assert_no_more_runs(1);
}

#[test]
fn q_stops_the_command_and_gives_the_terminal_back() {
    let fixture = Fixture::new();
    let script = fixture.script("sleep 60 & echo $! >> $LOG; wait");
    let mut terminal = fixture.watch_in_terminal(&[], &["sh", "-c", &script]);
    let child = fixture.wait_for_runs(1).remove(0);
    terminal.wait_for_mode(support::Mode::SingleKeys);
    terminal.type_text("q");
    assert_eq!(terminal.watch.wait_for_exit(), Some(0));
    terminal.wait_for_mode(support::Mode::Lines);
    assert!(!is_running(&child));
}

#[test]
fn a_signal_gives_the_terminal_back() {
    let fixture = Fixture::new();
    let mut terminal = start(&fixture, &[]);
    terminal.wait_for_mode(support::Mode::SingleKeys);
    assert_eq!(terminal.watch.interrupt(support::SIGTERM), Some(128 + support::SIGTERM));
    terminal.wait_for_mode(support::Mode::Lines);
}

#[test]
fn c_clears_and_h_explains() {
    let fixture = Fixture::new();
    let mut terminal = start(&fixture, &[]);
    terminal.type_text("x");
    terminal.type_text("c");
    terminal.wait_for_screen("\x1b[2J");
    terminal.type_text("h");
    terminal.watch.wait_for_output("p      pause");
    fixture.assert_no_more_runs(1);
}

#[test]
fn s_shows_the_latest_runs() {
    let fixture = Fixture::new();
    let mut terminal = fixture.watch_in_terminal(&["--summary"], &["sh", "-c", "test ! -e broken"]);
    terminal.watch.wait_for_output("command ended");
    fixture.write("broken", "");
    terminal.watch.wait_for_output("exit status: 1");
    terminal.type_text("s");
    terminal.watch.wait_for_output("last 2 runs: 1 ok, 1 failed");
    terminal.type_text("q");
    terminal.watch.wait_for_exit();
    assert_eq!(terminal.watch.output().matches("last 2 runs").count(), 2);
}

#[test]
fn keys_reach_all_rules() {
    let fixture = Fixture::new();
    let rule = |name: &str| format!("[[rule]]\nname = \"{name}\"\ncommand = \"echo {name} >> $LOG\"\n");
    fixture.write_config(&(rule("one") + &rule("two")));
    let mut terminal = fixture.watch_in_terminal(&["run", "--summary"], &[]);
    fixture.wait_for_runs(2);
    std::thread::sleep(Duration::from_millis(200));
    terminal.type_text("\n");
    let mut runs = fixture.wait_for_runs(4);
    runs.sort();
    assert_eq!(runs, ["one", "one", "two", "two"]);
    terminal.type_text("q");
    terminal.watch.wait_for_exit();
    terminal.watch.wait_for_output("one: last ");
    terminal.watch.wait_for_output("two: last ");
}
