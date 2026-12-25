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
    let root = fixture.path("").canonicalize().unwrap();
    let root = root.to_str().unwrap();
    let expected = [&format!("{root}/-a b;$(x).txt"), &format!("--in={root}"), "./-a b;$(x).txt", "end"];
    assert_eq!(fixture.wait_for_runs(4), expected);
}

#[test]
fn one_argument_per_changed_file() {
    let fixture = Fixture::new();
    let script = fixture.script("printf '%s ' \"$@\" >> $LOG; echo >> $LOG");
    let _watch =
        fixture.watch(&["--debounce", "300", "--exts", "a"], &["sh", "-c", &script, "sh", "{name}", "{dir}"]);
    std::thread::sleep(std::time::Duration::from_millis(300));
    fixture.write("1.a", "");
    fixture.write("2.a", "");
    let root = fixture.path("").canonicalize().unwrap();
    assert_eq!(fixture.wait_for_runs(1), [format!("1.a 2.a {} ", root.display())]);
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
