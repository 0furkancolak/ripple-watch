//! What reaches the command and how it is controlled.

mod support;

use support::{Fixture, is_running};

#[test]
fn changed_paths_replace_placeholders() {
    let fixture = Fixture::new();
    let script = fixture.script("printf '%s\\n' \"$@\" >> $LOG; echo end >> $LOG");
    let command = ["sh", "-c", &script, "sh", "{path}", "--in={dir}", "{name}"];
    let watch = fixture.watch(&["--exts", "txt"], &command);
    watch.wait_for_output("waiting for a change");
    fixture.assert_no_more_runs(0);

    fixture.write("-a b;$(x).txt", "");
    let file = fixture.path("-a b;$(x).txt");
    let root = fixture.root().display();
    let expected = [file.to_str().unwrap(), &format!("--in={root}"), "./-a b;$(x).txt", "end"];
    assert_eq!(fixture.wait_for_runs(4), expected);
}

#[test]
fn one_argument_per_changed_file() {
    let fixture = Fixture::new();
    let script = fixture.script("printf '%s ' \"$@\" >> $LOG; echo >> $LOG");
    let watch =
        fixture.watch(&["--debounce", "300", "--exts", "a"], &["sh", "-c", &script, "sh", "{name}", "{dir}"]);
    watch.wait_for_output("waiting for a change");
    fixture.write("1.a", "");
    fixture.write("2.a", "");
    assert_eq!(fixture.wait_for_runs(1), [format!("1.a 2.a {} ", fixture.root().display())]);
}

#[test]
fn a_deleted_file_does_not_stop_a_command_that_needs_files() {
    let fixture = Fixture::new();
    fixture.write("a", "");
    fixture.write("b", "");
    let script = fixture.script("echo $$ \"$@\" >> $LOG; exec sleep 60");
    let watch = fixture.watch(&["--debounce", "20"], &["sh", "-c", &script, "sh", "{name}"]);
    watch.wait_for_output("waiting for a change");
    fixture.write("a", "new");
    let run = fixture.wait_for_runs(1).remove(0);
    std::fs::remove_file(fixture.path("b")).unwrap();
    watch.wait_for_output("no changed file");
    fixture.assert_no_more_runs(1);
    assert!(is_running(run.split(' ').next().unwrap()));
}

#[cfg(unix)]
#[test]
fn enter_repeats_the_latest_paths() {
    let fixture = Fixture::new();
    let script = fixture.script("echo \"$@\" >> $LOG");
    let mut terminal = fixture.watch_in_terminal(&[], &["sh", "-c", &script, "sh", "{name}"]);
    terminal.watch.wait_for_output("waiting for a change");
    fixture.write("a", "");
    fixture.wait_for_runs(1);
    terminal.watch.wait_for_output("command ended");
    terminal.type_text("\n");
    assert_eq!(fixture.wait_for_runs(2), ["a", "a"]);
}

#[test]
fn placeholders_in_code_are_refused() {
    let fixture = Fixture::new();
    for command in [&["sh", "-c", "cat {path}"][..], &["env", "bash", "-ec", "cat {path}"], &["{name}"]] {
        let mut watch = fixture.watch(&[], command);
        assert_eq!(watch.wait_for_exit(), Some(2));
        watch.wait_for_output("{");
    }
    let script = fixture.script("echo '{name}' >> $LOG");
    let _watch = fixture.watch(&["--no-placeholders"], &["sh", "-c", &script]);
    assert_eq!(fixture.wait_for_runs(1), ["{name}"]);
}

#[cfg(unix)]
#[test]
fn the_stop_signal_can_be_chosen() {
    let fixture = Fixture::new();
    let script = fixture.script(
        "trap 'echo int >> $LOG; exit' INT; trap '' TERM; echo run >> $LOG; while :; do sleep 0.05; done",
    );
    let _watch = fixture.watch(&["--signal", "SIGINT"], &["bash", "-c", &script]);
    fixture.wait_for_runs(1);
    fixture.write("a", "");
    assert_eq!(fixture.wait_for_runs(3), ["run", "int", "run"]);
}

#[cfg(unix)]
#[test]
fn a_reload_signal_keeps_the_command_running() {
    let fixture = Fixture::new();
    // The child would log as well if the whole group got the signal.
    let script = fixture.script(
        "(trap 'echo child >> $LOG' HUP; while :; do sleep 0.05; done) &
         trap 'echo reload >> $LOG' HUP; echo $$ >> $LOG; while :; do sleep 0.05; done",
    );
    let mut watch = fixture.watch(&["--reload-signal=HUP"], &["bash", "-c", &script]);
    let server = fixture.wait_for_runs(1).remove(0);
    for count in 2..=3 {
        fixture.write("a", &count.to_string());
        fixture.wait_for_runs(count);
    }
    watch.wait_for_output("sent SIGHUP");
    fixture.assert_no_more_runs(3);
    assert_eq!(fixture.runs()[1..], ["reload", "reload"]);
    assert!(is_running(&server));
    assert_eq!(watch.interrupt(support::SIGTERM), Some(128 + support::SIGTERM));
    assert!(!is_running(&server));
}

#[cfg(unix)]
#[test]
fn a_change_starts_an_ended_command_again_instead_of_reloading_it() {
    let fixture = Fixture::new();
    let watch = fixture.watch_and_log_runs(&["--reload-signal", "HUP"]);
    watch.wait_for_output("command ended");
    fixture.write("a", "");
    fixture.wait_for_runs(2);
}

#[cfg(unix)]
#[test]
fn reloads_that_cause_themselves_are_slowed_down() {
    let fixture = Fixture::new();
    let script = fixture.script(
        "trap 'echo reload >> $LOG; date +%N > state' HUP; echo run >> $LOG; while :; do sleep 0.02; done",
    );
    let watch = fixture.watch(&["--reload-signal", "HUP"], &["bash", "-c", &script]);
    fixture.wait_for_runs(1);
    std::thread::sleep(std::time::Duration::from_millis(200));
    fixture.write("state", "");
    watch.wait_for_output("on every run");
    assert!(fixture.runs().len() <= 10, "{:?}", fixture.runs());
}

#[test]
fn a_command_that_takes_too_long_is_stopped_with_its_children() {
    let fixture = Fixture::new();
    let script = fixture.script("sleep 60 & echo $! >> $LOG; wait");
    let watch = fixture.watch(&["--timeout", "300"], &["sh", "-c", &script]);
    let child = fixture.wait_for_runs(1).remove(0);
    watch.wait_for_output("timed out");
    assert!(!is_running(&child));
    fixture.assert_no_more_runs(1);
    fixture.write("a", "");
    fixture.wait_for_runs(2);
}
