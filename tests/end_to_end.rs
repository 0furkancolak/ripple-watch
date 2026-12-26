//! Runs the real program against real files and processes.

mod support;

use std::fs;
use std::io::Read;
use std::thread;
use std::time::{Duration, Instant};

use support::{Fixture, is_running, run_with_closed_stdout, wait_until};

#[test]
fn a_change_reruns_the_command() {
    let fixture = Fixture::new();
    let _watch = fixture.watch_and_log_runs(&[]);
    fixture.wait_for_runs(1);

    fixture.write("a.txt", "new");
    fixture.wait_for_runs(2);
    fixture.assert_no_more_runs(2);
}

#[test]
fn a_burst_of_changes_causes_one_run() {
    let fixture = Fixture::new();
    let _watch = fixture.watch_and_log_runs(&["--debounce", "300"]);
    fixture.wait_for_runs(1);

    for number in 0..20 {
        fixture.write(&format!("file{number}"), "");
    }
    fixture.wait_for_runs(2);
    fixture.assert_no_more_runs(2);
}

#[test]
fn ignored_files_do_not_rerun_the_command() {
    let fixture = Fixture::new();
    fixture.write(".gitignore", "target/\n");
    fixture.write("target/old", "");
    let _watch = fixture.watch_and_log_runs(&["-i", "*.log"]);
    fixture.wait_for_runs(1);

    fixture.write("target/new", "");
    fixture.write("a.log", "");
    fixture.assert_no_more_runs(1);

    fixture.write("a.txt", "");
    fixture.wait_for_runs(2);
}

#[test]
fn files_in_new_directories_are_noticed() {
    let fixture = Fixture::new();
    let _watch = fixture.watch_and_log_runs(&[]);
    fixture.wait_for_runs(1);
    fixture.write("new/nested/first", "");
    fixture.wait_for_runs(2);
    fixture.assert_no_more_runs(2);

    fixture.write("new/nested/second", "");
    fixture.wait_for_runs(3);
}

#[test]
fn a_change_during_a_run_replaces_that_run() {
    let fixture = Fixture::new();
    let script = fixture.script("echo $$ >> $LOG; exec sleep 60");
    let _watch = fixture.watch(&[], &["sh", "-c", &script]);
    let first = fixture.wait_for_runs(1)[0].clone();

    fixture.write("a.txt", "");
    let second = fixture.wait_for_runs(2)[1].clone();

    assert!(!is_running(&first));
    assert!(is_running(&second));
}

#[cfg(unix)]
#[test]
fn the_next_run_waits_until_stubborn_processes_are_killed() {
    let fixture = Fixture::new();
    // The background shell ignores SIGTERM and outlives its parent.
    let stubborn = "trap \"\" TERM; echo $$ >> $LOG; while :; do sleep 1; done";
    let script = fixture.script(&format!(
        "for pid in $(cat $LOG); do ps -o stat= -p $pid | grep -v Z && echo overlap >> $LOG; done; \
         sh -c '{stubborn}' & wait"
    ));
    fixture.clear_log();
    let _watch = fixture.watch(&["--grace", "300"], &["sh", "-c", &script]);
    let first = fixture.wait_for_runs(1)[0].clone();

    fixture.write("a.txt", "");
    let runs = fixture.wait_for_runs(2);

    assert!(!is_running(&first));
    assert!(!runs.contains(&"overlap".to_string()), "{runs:?}");
}

#[test]
fn background_processes_of_an_ended_command_are_stopped() {
    let fixture = Fixture::new();
    let script = fixture.script("sleep 60 & echo $! >> $LOG");
    let watch = fixture.watch(&[], &["sh", "-c", &script]);
    let first = fixture.wait_for_runs(1)[0].clone();
    watch.wait_for_output("command ended");
    assert!(is_running(&first));

    fixture.write("a.txt", "");
    fixture.wait_for_runs(2);
    assert!(!is_running(&first));
}

#[cfg(unix)]
#[test]
fn files_written_while_stopping_do_not_cause_an_endless_loop() {
    let fixture = Fixture::new();
    let script =
        fixture.script("trap 'date > state; exit' TERM; echo run >> $LOG; while :; do sleep 0.05; done");
    let _watch = fixture.watch(&[], &["sh", "-c", &script]);
    fixture.wait_for_runs(1);

    fixture.write("a.txt", "");
    fixture.wait_for_runs(2);
    fixture.assert_no_more_runs(2);
}

#[test]
fn signals_stop_the_command_and_its_children() {
    for (signal, exit_code) in support::END_SIGNALS {
        let fixture = Fixture::new();
        let script = fixture.script("sleep 60 & echo $! >> $LOG; echo $$ >> $LOG; wait");
        let mut watch = fixture.watch(&[], &["sh", "-c", &script]);
        let processes = fixture.wait_for_runs(2);

        assert_eq!(watch.interrupt(signal), Some(exit_code));
        assert!(processes.iter().all(|process| !is_running(process)));
    }
}

#[cfg(unix)]
#[test]
fn a_signal_during_the_grace_period_prevents_the_next_run() {
    let fixture = Fixture::new();
    let script = fixture.script("trap '' TERM; echo run >> $LOG; while :; do sleep 1; done");
    let mut watch = fixture.watch(&["--grace", "1500"], &["sh", "-c", &script]);
    fixture.wait_for_runs(1);

    fixture.write("a.txt", "");
    watch.wait_for_output("changed");
    thread::sleep(Duration::from_millis(500));
    assert_eq!(watch.interrupt(support::SIGINT), Some(128 + support::SIGINT));
    assert_eq!(fixture.runs().len(), 1);
}

#[test]
fn a_single_file_is_followed_across_replacement() {
    let fixture = Fixture::new();
    fixture.write("config", "old");
    let _watch = fixture.watch_and_log_runs(&["-w", "config"]);
    fixture.wait_for_runs(1);

    fixture.write("neighbour", "");
    fixture.assert_no_more_runs(1);

    for expected_runs in [2, 3] {
        fixture.write("config.tmp", "new");
        fs::rename(fixture.path("config.tmp"), fixture.path("config")).unwrap();
        fixture.wait_for_runs(expected_runs);
    }
}

#[test]
fn a_file_inside_a_watched_tree_does_not_narrow_the_watch() {
    let fixture = Fixture::new();
    fixture.write("sub/a", "");
    fixture.write("sub/deep/b", "");
    let _watch = fixture.watch_and_log_runs(&["-w", ".", "-w", "sub/a"]);
    fixture.wait_for_runs(1);

    fixture.write("sub/deep/b", "new");
    fixture.wait_for_runs(2);
}

#[test]
fn a_command_that_cannot_start_is_retried_after_a_change() {
    let fixture = Fixture::new();
    let watch = fixture.watch(&[], &["./tool"]);
    watch.wait_for_output("cannot start");
    watch.wait_for_output("waiting for a change");

    fixture.write_program("tool", "echo run >> $LOG");
    fixture.wait_for_runs(1);
}

#[test]
fn losing_the_watched_directory_ends_the_program_and_the_command() {
    let fixture = Fixture::new();
    fixture.write("src/a", "");
    let script = fixture.script("echo $$ >> $LOG; exec sleep 60");
    let mut watch = fixture.watch(&["-w", "src"], &["sh", "-c", &script]);
    let command = fixture.wait_for_runs(1)[0].clone();

    fs::remove_dir_all(fixture.path("src")).unwrap();
    assert_eq!(watch.wait_for_exit(), Some(1));
    watch.wait_for_output("was removed or replaced");
    assert!(!is_running(&command));
}

#[test]
fn invalid_input_is_reported() {
    let fixture = Fixture::new();
    let cases: [(&[&str], i32, &str); 4] = [
        (&[], 2, "no command given"),
        (&["--debounce", "soon", "true"], 2, "--debounce"),
        (&["-w", "missing", "true"], 1, "cannot watch"),
        (&["-i", "a{b", "true"], 1, "invalid ignore pattern"),
    ];
    for (arguments, exit_code, message) in cases {
        let mut watch = fixture.watch(arguments, &[]);
        assert_eq!(watch.wait_for_exit(), Some(exit_code), "{arguments:?}");
        watch.wait_for_output(message);
    }
}

#[cfg(unix)]
#[test]
fn replacing_a_parent_of_the_watched_directory_ends_the_program() {
    let fixture = Fixture::new();
    fixture.write("up/src/a", "");
    let mut watch = fixture.watch_and_log_runs(&["-w", "up/src"]);
    fixture.wait_for_runs(1);

    fs::rename(fixture.path("up"), fixture.path("old")).unwrap();
    fixture.write("up/src/a", "new");
    assert_eq!(watch.wait_for_exit(), Some(1));
    watch.wait_for_output("was removed or replaced");
}

#[cfg(unix)]
#[test]
fn unreadable_directories_do_not_prevent_the_start() {
    let fixture = Fixture::new();
    fixture.write(".gitignore", "ignored/\n");
    fixture.write("ignored/a", "");
    fixture.write("private/a", "");
    fixture.set_mode("ignored", 0o000);
    fixture.set_mode("private", 0o000);
    let watch = fixture.watch_and_log_runs(&[]);
    fixture.wait_for_runs(1);

    fixture.write("a.txt", "");
    fixture.wait_for_runs(2);
    let output = watch.output();
    // The superuser may read everything and gets no warning. FSEvents covers unreadable directories
    // too, which the test below proves, so a warning would be wrong on macOS.
    let is_restricted = cfg!(target_os = "linux") && fs::read_dir(fixture.path("private")).is_err();
    assert_eq!(output.contains("not watching") && output.contains("private"), is_restricted, "{output}");
    assert!(!output.contains("ignored"), "{output}");

    fixture.set_mode("ignored", 0o755);
    fixture.set_mode("private", 0o755);
}

#[cfg(target_os = "macos")]
#[test]
fn changes_in_an_unreadable_directory_are_noticed() {
    let fixture = Fixture::new();
    fixture.write("private/a", "");
    fixture.set_mode("private", 0o300);
    let _watch = fixture.watch_and_log_runs(&[]);
    fixture.wait_for_runs(1);

    fs::write(fixture.path("private/a"), "new").unwrap();
    fixture.wait_for_runs(2);
    fixture.set_mode("private", 0o755);
}

/// The name of the watched file still leads to it, because the file system ignores the case.
#[cfg(any(target_os = "macos", windows))]
#[test]
fn a_watched_file_stays_watched_when_only_the_case_of_its_name_changes() {
    let fixture = Fixture::new();
    fixture.write("notes.txt", "");
    let _watch = fixture.watch_and_log_runs(&["-w", "notes.txt"]);
    fixture.wait_for_runs(1);

    fs::rename(fixture.path("notes.txt"), fixture.path("Notes.txt")).unwrap();
    fixture.wait_for_runs(2);
    fixture.assert_no_more_runs(2);
    fixture.write("Notes.txt", "new");
    fixture.wait_for_runs(3);
}

#[cfg(target_os = "linux")]
#[test]
fn ignored_directories_are_not_registered_until_the_rules_change() {
    let fixture = Fixture::new();
    fixture.write(".gitignore", "target/\n");
    fixture.write("target/debug/a", "");
    fixture.write("src/a", "");
    let watch = fixture.watch_and_log_runs(&[]);
    fixture.wait_for_runs(1);
    assert_eq!(watch.registered_directories(), 2);

    fixture.write(".gitignore", "");
    fixture.wait_for_runs(2);
    assert_eq!(watch.registered_directories(), 4);

    fixture.write("target/debug/a", "new");
    fixture.wait_for_runs(3);
}

#[test]
fn a_directory_moved_into_the_tree_is_followed() {
    let fixture = Fixture::new();
    fixture.write("tree/a", "");
    fixture.write("other/deep/b", "");
    let _watch = fixture.watch_and_log_runs(&["-w", "tree"]);
    fixture.wait_for_runs(1);

    fs::rename(fixture.path("other"), fixture.path("tree/other")).unwrap();
    fixture.wait_for_runs(2);
    fixture.write("tree/other/deep/b", "new");
    fixture.wait_for_runs(3);
}

#[test]
fn help_survives_a_closed_pipe() {
    assert_eq!(run_with_closed_stdout("--help"), Some(0));
    assert_eq!(run_with_closed_stdout("--version"), Some(0));
}

/// What editors leave next to a file that is open or being saved.
const EDITOR_FILES: [&str; 13] = [
    ".Makefile.swp",
    ".Makefile.swpx",
    ".swpx",
    ".a.txt.swp",
    ".a.txt.swo",
    ".a.txt.swx",
    ".swp",
    "4913",
    "a.txt~",
    ".#a.txt",
    "#a.txt#",
    ".DS_Store",
    "sub/.b.txt.swp",
];

#[test]
fn temporary_editor_files_do_not_rerun_the_command() {
    let fixture = Fixture::new();
    fixture.write("sub/b.txt", "");
    let watch = fixture.watch_and_log_runs(&[]);
    fixture.wait_for_runs(1);

    for name in EDITOR_FILES {
        fixture.write(name, "");
        fs::remove_file(fixture.path(name)).unwrap();
    }
    fixture.assert_no_more_runs(1);
    assert!(!watch.output().contains("changed"), "{}", watch.output());
}

#[test]
fn saving_through_a_backup_and_a_temporary_file_is_noticed() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "old");
    let watch = fixture.watch_and_log_runs(&[]);
    fixture.wait_for_runs(1);

    // Like vim: move the original away, write a new file, drop the backup.
    fixture.write(".a.txt.swp", "");
    fs::rename(fixture.path("a.txt"), fixture.path("a.txt~")).unwrap();
    fixture.write("a.txt", "new");
    fs::remove_file(fixture.path("a.txt~")).unwrap();
    fixture.wait_for_runs(2);
    watch.wait_for_output(&format!("{}a.txt\"", support::SHOWN_SEPARATOR));
    fixture.assert_no_more_runs(2);

    // Like many other editors: move a finished temporary file into place.
    fixture.write("a.txt~", "newer");
    fs::rename(fixture.path("a.txt~"), fixture.path("a.txt")).unwrap();
    fixture.wait_for_runs(3);
}

#[test]
fn default_ignores_can_be_turned_off() {
    for options in [["--no-default-ignores"].as_slice(), &["-i", "!*~"]] {
        let fixture = Fixture::new();
        let _watch = fixture.watch_and_log_runs(options);
        fixture.wait_for_runs(1);
        fixture.write("a.txt~", "");
        fixture.wait_for_runs(2);
    }
}

#[test]
fn arguments_never_appear_in_the_status_lines() {
    const SECRET: &str = "made-up-secret";
    for (program, status) in [("true", "command ended"), ("./missing", "cannot start")] {
        let fixture = Fixture::new();
        let mut watch = fixture.watch(&[], &[program, "--token", SECRET]);
        watch.wait_for_output(&format!("running {program}\n"));
        watch.wait_for_output(status);
        fixture.write("a.txt", "");
        watch.wait_for_output("changed");
        watch.interrupt(support::SIGINT);

        let output = watch.output();
        assert!(!output.contains(SECRET) && !output.contains("--token"), "{output}");
    }
}

/// Runs that an unprotected loop exceeds many times over in the same period.
const MAX_RUNS_OF_A_SLOWED_LOOP: usize = 9;

#[test]
fn a_command_that_changes_a_watched_file_is_slowed_down() {
    let fixture = Fixture::new();
    let script = fixture.script("echo run >> $LOG; date +%N > 'state [1].txt'");
    let watch = fixture.watch(&[], &["sh", "-c", &script]);
    watch.wait_for_output("changes \"");
    let output = watch.output();
    assert!(output.contains("state [1].txt"), "{output}");
    let quote = if cfg!(windows) { '"' } else { '\'' };
    assert!(output.contains(&format!(r"-i {quote}/state \[1\].txt{quote}")), "{output}");

    thread::sleep(Duration::from_secs(2));
    let runs = fixture.runs().len();
    assert!(runs <= MAX_RUNS_OF_A_SLOWED_LOOP, "{runs} runs");
}

#[test]
fn the_suggested_pattern_ends_the_loop() {
    let fixture = Fixture::new();
    let script = fixture.script("echo run >> $LOG; date +%N > 'state [1].txt'");
    let _watch = fixture.watch(&["-i", r"/state \[1\].txt"], &["sh", "-c", &script]);
    fixture.wait_for_runs(1);
    fixture.assert_no_more_runs(1);
}

#[test]
fn a_loop_through_ever_new_files_is_slowed_down() {
    let fixture = Fixture::new();
    let script = fixture.script("echo run >> $LOG; touch out-$(date +%s%N)");
    let watch = fixture.watch(&[], &["sh", "-c", &script]);
    watch.wait_for_output("changes files such as");
}

#[test]
fn a_user_edit_runs_at_once_while_a_loop_is_slowed_down() {
    let fixture = Fixture::new();
    let script = fixture.script("cat input >> $LOG; date +%N > state");
    fixture.write("input", "old\n");
    let watch = fixture.watch(&[], &["sh", "-c", &script]);
    watch.wait_for_output("next run in 4s");

    let edited = Instant::now();
    fixture.write("input", "new\n");
    fixture.wait_for_run("new");
    assert!(edited.elapsed() < Duration::from_secs(2), "{:?}", edited.elapsed());
}

#[test]
fn a_user_who_saves_all_the_time_is_not_slowed_down() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "0\n");
    let script = fixture.script("cat a.txt >> $LOG; exec sleep 60");
    let watch = fixture.watch(&[], &["sh", "-c", &script]);
    fixture.wait_for_runs(1);

    // The `sh` of Git needs longer to start.
    let interval = Duration::from_millis(if cfg!(windows) { 700 } else { 300 });
    for number in 1..=20 {
        thread::sleep(interval);
        fixture.write("a.txt", &format!("{number}\n"));
    }
    fixture.wait_for_run("20");
    let runs = fixture.runs().len();
    assert!(runs >= 15, "{runs} runs");
    assert!(!watch.output().contains("next run in"), "{}", watch.output());
}

#[test]
fn queue_lets_the_run_finish_and_then_runs_once_more() {
    let fixture = Fixture::new();
    let script = fixture.script("echo start >> $LOG; sleep 1; echo end >> $LOG");
    let _watch = fixture.watch(&["--on-busy", "queue"], &["sh", "-c", &script]);
    fixture.wait_for_runs(1);

    fixture.write("a.txt", "");
    thread::sleep(Duration::from_millis(400));
    fixture.write("b.txt", "");
    assert_eq!(fixture.wait_for_runs(4), ["start", "end", "start", "end"]);
    fixture.assert_no_more_runs(4);
}

#[test]
fn ignore_drops_changes_made_while_the_command_runs() {
    let fixture = Fixture::new();
    let script = fixture.script("echo start >> $LOG; sleep 1; date > state; echo end >> $LOG");
    let watch = fixture.watch(&["--on-busy=ignore"], &["sh", "-c", &script]);
    fixture.wait_for_runs(1);

    fixture.write("a.txt", "");
    fixture.wait_for_runs(2);
    watch.wait_for_output("command ended");
    fixture.assert_no_more_runs(2);

    fixture.write("a.txt", "new");
    fixture.wait_for_runs(3);
}

#[test]
fn background_processes_do_not_make_the_command_busy() {
    for on_busy in ["queue", "ignore"] {
        let fixture = Fixture::new();
        let script = fixture.script("sleep 60 & echo run >> $LOG");
        let watch = fixture.watch(&["--on-busy", on_busy], &["sh", "-c", &script]);
        watch.wait_for_output("command ended");
        // The time of a file lags behind the clock, by up to 16 ms on Windows. A change right after
        // the end would look like one of the command.
        thread::sleep(Duration::from_millis(50));

        fixture.write("a.txt", "");
        fixture.wait_for_runs(2);
    }
}

#[test]
fn postpone_waits_for_the_first_change() {
    let fixture = Fixture::new();
    fixture.write("old.txt", "");
    let watch = fixture.watch_and_log_runs(&["--postpone"]);
    watch.wait_for_output("waiting for a change");
    fixture.assert_no_more_runs(0);

    fixture.write("a.txt", "");
    fixture.wait_for_runs(1);
    fixture.assert_no_more_runs(1);
}

#[test]
fn only_the_given_extensions_rerun_the_command() {
    let fixture = Fixture::new();
    fixture.write("Makefile", "");
    fixture.write("outside/moved/deep/lib.rs", "");
    fixture.write("src/a.txt", "");
    let options = ["--exts", "rs,.toml", "-w", "src", "-w", "Makefile"];
    let _watch = fixture.watch_and_log_runs(&options);
    fixture.wait_for_runs(1);

    fixture.write("src/a.txt", "new");
    fixture.write("src/rs", "");
    fs::create_dir(fixture.path("src/empty")).unwrap();
    fixture.assert_no_more_runs(1);

    fixture.write("src/main.rs", "");
    fixture.wait_for_runs(2);
    fixture.write("src/Cargo.toml", "");
    fixture.wait_for_runs(3);
    // An explicitly watched file always counts.
    fixture.write("Makefile", "new");
    fixture.wait_for_runs(4);
    // Only the directory is reported, not the files that came with it.
    fs::rename(fixture.path("outside/moved"), fixture.path("src/moved")).unwrap();
    fixture.wait_for_runs(5);
}

#[cfg(unix)]
const CLEAR_SCREEN: &str = "\u{1b}[2J";

#[cfg(unix)]
#[test]
fn clear_empties_a_terminal() {
    let fixture = Fixture::new();
    let mut terminal = fixture.watch_in_terminal(&["--clear"], &["echo", "hello"]);
    terminal.wait_for_screen("hello");
    assert!(terminal.screen().contains(CLEAR_SCREEN));
}

#[test]
fn clear_leaves_a_file_alone() {
    let fixture = Fixture::new();
    let (mut watch, mut stdout) = fixture.watch_with_piped_stdout(&["--clear"], &["echo", "hello"]);
    watch.wait_for_output("command ended");
    watch.interrupt(support::SIGINT);
    let mut text = String::new();
    stdout.read_to_string(&mut text).unwrap();
    assert_eq!(text, "hello\n");
}

#[test]
fn the_command_learns_which_paths_changed() {
    let fixture = Fixture::new();
    let script =
        fixture.script("echo \"[$RIPPLE_WATCH_CHANGED_PATHS]\" >> $LOG; test ! -e slow || exec sleep 60");
    let watch = fixture.watch(&[], &["sh", "-c", &script]);
    assert_eq!(fixture.wait_for_runs(1), ["[]"]);

    fixture.write("a b.txt", "");
    fixture.write("sub/c.txt", "");
    fixture.wait_for_run_containing("c.txt");
    let runs = fixture.runs().join("\n");
    assert!(runs.contains(fixture.path("a b.txt").to_str().unwrap()), "{runs}");

    // A run that is still going on would be interrupted and hand its changes to the next one.
    wait_until("the end of the run", || {
        watch.output().lines().last().is_some_and(|line| line.contains("command ended"))
    });

    // This run is interrupted, so the next one has to deal with its changes as well.
    fixture.write("slow", "");
    fixture.wait_for_run_containing("slow");
    let before = fixture.runs().len();
    fixture.write("next.txt", "");
    fixture.wait_for_run_containing("next.txt");
    let runs = fixture.runs()[before..].join("\n");
    assert!(runs.contains(fixture.path("slow").to_str().unwrap()) && !runs.contains("a b.txt"), "{runs}");
}

#[cfg(unix)]
#[test]
fn enter_runs_the_command_again_without_taking_its_input() {
    let fixture = Fixture::new();
    // `cat` ends at once, because the command has an empty input of its own.
    let script = fixture.script("cat >> $LOG; echo $$ >> $LOG; test -e quick || exec sleep 60");
    let mut terminal = fixture.watch_in_terminal(&["--on-busy", "ignore"], &["sh", "-c", &script]);
    terminal.watch.wait_for_output("press Enter to run again");
    let first = fixture.wait_for_runs(1)[0].clone();

    terminal.type_text("\n");
    fixture.wait_for_runs(2);
    assert!(!is_running(&first));
    fixture.assert_no_more_runs(2);
}

#[cfg(unix)]
#[test]
fn enter_skips_the_pause_of_a_slowed_loop() {
    let fixture = Fixture::new();
    let script = fixture.script("echo run >> $LOG; date +%N > state");
    let mut terminal = fixture.watch_in_terminal(&[], &["sh", "-c", &script]);
    terminal.watch.wait_for_output("next run in 4s");
    let runs = fixture.runs().len();

    let typed = Instant::now();
    terminal.type_text("\n");
    fixture.wait_for_runs(runs + 1);
    assert!(typed.elapsed() < Duration::from_secs(2));
}

#[test]
fn the_duration_of_a_run_is_shown() {
    let fixture = Fixture::new();
    let watch = fixture.watch(&[], &["sleep", "0.3"]);
    watch.wait_for_output("command ended: exit status: 0 after 3");
}

#[test]
fn a_removed_directory_is_waited_for_on_request() {
    let fixture = Fixture::new();
    fixture.write("src/a", "");
    let watch = fixture.watch_and_log_runs(&["--wait-for-removed", "-w", "src"]);
    fixture.wait_for_runs(1);

    fs::remove_dir_all(fixture.path("src")).unwrap();
    watch.wait_for_output("waiting for it to come back");
    fixture.assert_no_more_runs(1);

    fixture.write("src/new/a", "");
    fixture.wait_for_runs(2);
    fixture.assert_no_more_runs(2);
    fixture.write("src/new/a", "new");
    fixture.wait_for_runs(3);
}

#[cfg(unix)]
#[test]
fn the_current_directory_may_be_replaced_as_well() {
    let fixture = Fixture::new();
    fixture.write("input", "old\n");
    let script = fixture.script("cat input >> $LOG");
    let _watch = fixture.watch(&["--wait-for-removed"], &["sh", "-c", &script]);
    fixture.wait_for_runs(1);

    fs::remove_dir_all(fixture.path("")).unwrap();
    fixture.write("input", "new\n");
    fixture.wait_for_run("new");
    fixture.write("input", "newer\n");
    fixture.wait_for_run("newer");
}
