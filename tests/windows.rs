//! What is different on Windows: cmd, Ctrl+Break, job objects and the console.
#![cfg(windows)]

mod support;

use std::fs::{self, File};
use std::os::windows::io::AsRawHandle;
use std::thread;
use std::time::Duration;

use support::{Fixture, SIGTERM, Watch, is_running, wait_until};
use windows_sys::Win32::System::Console::{
    CONSOLE_MODE, ENABLE_LINE_INPUT, GetConsoleMode, INPUT_RECORD, INPUT_RECORD_0, KEY_EVENT,
    KEY_EVENT_RECORD, KEY_EVENT_RECORD_0, WriteConsoleInputW,
};

/// Starts a program that starts another one in the background, and logs the number of each.
const TREE: &str = "
$child = Start-Process ping -ArgumentList '-n 300 127.0.0.1' -NoNewWindow -PassThru
[IO.File]::AppendAllText(\"$LOG\", \"$PID`n$($child.Id)`n\")
";
const RUN_TREE: [&str; 6] = ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "tree.ps1"];

/// Ends properly after Ctrl+Break and writes a watched file while doing so.
const POLITE: &str = "
import signal, sys, time
def log(text):
    with open('$LOG', 'a') as file:
        file.write(text + '\\n')
def end(number, frame):
    with open('state', 'w') as file:
        file.write(str(time.time()))
    log('end')
    sys.exit()
signal.signal(signal.SIGBREAK, end)
log('run')
while True:
    time.sleep(0.05)
";

fn with_tree(end: &str) -> Fixture {
    let fixture = Fixture::new();
    let script = fixture.script(TREE);
    fixture.write("tree.ps1", &(script + end));
    fixture
}

fn start_tree(fixture: &Fixture) -> Watch {
    fixture.watch(&["--exts", "txt"], &RUN_TREE)
}

#[track_caller]
fn assert_that_nothing_is_left(processes: &[String]) {
    assert!(processes.len() >= 2, "{processes:?}");
    for process in processes {
        wait_until(&format!("process {process} to end"), || !is_running(process));
    }
}

#[test]
fn is_running_recognizes_a_running_process() {
    assert!(is_running(&std::process::id().to_string()));
}

#[test]
fn a_change_ends_everything_that_the_command_started() {
    let fixture = with_tree("Start-Sleep 300");
    let _watch = start_tree(&fixture);
    let first_tree = fixture.wait_for_runs(2);
    assert!(first_tree.iter().all(|process| is_running(process)));

    fixture.write("a.txt", "");
    let runs = fixture.wait_for_runs(4);
    assert_that_nothing_is_left(&runs[..2]);
    assert!(runs[2..].iter().all(|process| is_running(process)));
}

#[test]
fn an_ended_command_leaves_a_background_process_until_the_next_run() {
    let fixture = with_tree("");
    let watch = start_tree(&fixture);
    watch.wait_for_output("command ended");
    let background = fixture.wait_for_runs(2).remove(1);
    assert!(is_running(&background));

    fixture.write("a.txt", "");
    let runs = fixture.wait_for_runs(4);
    assert_that_nothing_is_left(&runs[..2]);
}

#[test]
fn ctrl_break_leaves_no_process() {
    let fixture = with_tree("Start-Sleep 300");
    let mut watch = start_tree(&fixture);
    let processes = fixture.wait_for_runs(2);
    assert_eq!(watch.interrupt(SIGTERM), Some(128 + SIGTERM));
    assert_that_nothing_is_left(&processes);
}

/// Unlike on other systems, where nobody is left to end them.
#[test]
fn a_killed_ripple_watch_leaves_no_process() {
    let fixture = with_tree("Start-Sleep 300");
    let mut watch = start_tree(&fixture);
    let processes = fixture.wait_for_runs(2);
    watch.kill();
    assert_that_nothing_is_left(&processes);
}

/// The file that the command writes at its end must not start the next run, with and without polling.
#[test]
fn a_command_may_end_properly_and_write_files_after_ctrl_break() {
    for options in [&["--grace", "10000"][..], &["--grace", "10000", "--poll", "50"]] {
        let fixture = Fixture::new();
        let polite = tempfile::tempdir().unwrap();
        let program = polite.path().join("polite.py");
        fs::write(&program, fixture.script(POLITE)).unwrap();
        let watch = fixture.watch(options, &["python", program.to_str().unwrap()]);
        fixture.wait_for_runs(1);
        fixture.write("a.txt", "");
        assert_eq!(fixture.wait_for_runs(3), ["run", "end", "run"]);
        fixture.assert_no_more_runs(3);
        watch.wait_for_output("previous run stopped");
    }
}

#[test]
fn the_next_run_waits_until_a_stubborn_command_is_killed() {
    let fixture = Fixture::new();
    // ping only prints its numbers after Ctrl+Break.
    let watch = fixture.watch(&["--grace", "300"], &["ping", "-n", "60", "127.0.0.1"]);
    watch.wait_for_output("running ping");
    thread::sleep(Duration::from_secs(1));
    fixture.write("a.txt", "");
    watch.wait_for_output("previous run killed after the grace period\n[ripple-watch] running ping");
}

#[test]
fn an_interrupt_during_the_grace_period_prevents_the_next_run() {
    let fixture = Fixture::new();
    let mut watch = fixture.watch(&["--grace", "1500"], &["ping", "-n", "60", "127.0.0.1"]);
    watch.wait_for_output("running ping");
    thread::sleep(Duration::from_secs(1));
    fixture.write("a.txt", "");
    watch.wait_for_output("changed");
    thread::sleep(Duration::from_millis(500));
    assert_eq!(watch.interrupt(SIGTERM), Some(128 + SIGTERM));
    assert_eq!(watch.output().matches("running ping").count(), 1);
}

#[test]
fn cmd_runs_shell_commands_and_hooks() {
    let fixture = Fixture::new();
    let log = fixture.script("$LOG");
    let rule = format!(
        "[[rule]]\nname = 'a'\ncommand = '(echo \"a b\")>>\"{log}\" && cmd /c exit 3'\n\
         on-failure = '(echo %RIPPLE_WATCH_EXIT_CODE%)>>\"{log}\"'\n"
    );
    fixture.write("ripple-watch.toml", &rule);
    assert_eq!(fixture.output_of(&["check"]), ("a: ok\n".into(), Some(0)));
    let _watch = fixture.watch(&["run"], &[]);
    assert_eq!(fixture.wait_for_runs(2), ["\"a b\"", "3"]);
}

/// Windows keeps a directory as long as a program works in it.
#[test]
fn the_current_directory_cannot_be_removed() {
    let fixture = Fixture::new();
    let script = fixture.script("cat input >> $LOG");
    fixture.write("input", "old\n");
    let _watch = fixture.watch(&["--wait-for-removed"], &["sh", "-c", &script]);
    fixture.wait_for_runs(1);

    assert!(fs::remove_dir(fixture.path("")).is_err());
    fixture.write("input", "new\n");
    fixture.wait_for_run("new");
}

#[test]
fn a_batch_file_gets_file_names_that_look_like_code() {
    let fixture = Fixture::new();
    fixture.write("tool.cmd", &format!("@echo %1>>\"{}\"\r\n", fixture.script("$LOG")));
    let watch = fixture.watch(&["--exts", "txt"], &["./tool", "{name}"]);
    watch.wait_for_output("waiting for a change");
    fixture.write("a&echo hacked.txt", "");
    assert_eq!(fixture.wait_for_runs(1), ["\"a&echo hacked.txt\""]);
    fixture.assert_no_more_runs(1);
}

#[test]
fn what_windows_cannot_do_is_refused() {
    let fixture = Fixture::new();
    let several_lines = "[[rule]]\nname = 'a'\ncommand = '''\necho a\necho b\n'''\n";
    fixture.write("lines.toml", several_lines);
    let cases: [(&[&str], &str); 4] = [
        (&["--reload-signal", "TERM", "make"], "Windows has no signal that reloads"),
        (&["--signal", "HUP", "make"], "\"HUP\" is not one of KILL, TERM"),
        (&["cmd", "/c", "type {path}"], "file names as code"),
        (&["run", "--config", "lines.toml"], "one line"),
    ];
    for (arguments, message) in cases {
        let mut watch = fixture.watch(arguments, &[]);
        assert_eq!(watch.wait_for_exit(), Some(2), "{arguments:?}");
        watch.wait_for_output(message);
    }
}

/// So the watched directory can only disappear by being removed or renamed itself.
#[test]
fn windows_does_not_move_a_directory_around_a_watched_one() {
    let fixture = Fixture::new();
    fixture.write("up/src/a", "");
    let _watch = fixture.watch_and_log_runs(&["-w", "up/src"]);
    fixture.wait_for_runs(1);
    assert!(fs::rename(fixture.path("up"), fixture.path("old")).is_err());
    fixture.write("up/src/a", "new");
    fixture.wait_for_runs(2);
}

#[test]
fn files_in_an_ignored_place_do_not_count_through_their_directory() {
    let fixture = Fixture::new();
    fixture.write(".gitignore", "*.log\n");
    fixture.write("sub/a.txt", "");
    let _watch = fixture.watch_and_log_runs(&[]);
    fixture.wait_for_runs(1);
    fixture.write("sub/new.log", "");
    fs::remove_file(fixture.path("sub/new.log")).unwrap();
    fixture.assert_no_more_runs(1);
}

#[test]
fn a_missing_notifier_is_only_a_warning() {
    let fixture = Fixture::new();
    let nothing = tempfile::tempdir().unwrap();
    let command = ["cmd", "/c", "exit 1"];
    let watch = fixture.watch_with_only_programs(nothing.path(), &["--notify"], &command);
    watch.wait_for_output("cannot show a notification");
    watch.wait_for_output("command ended");
}

/// The console is shared by all tests of this file, so one test does everything with keys.
#[test]
fn single_keys_work_in_a_console() {
    support::prepare_for_signals(&mut std::process::Command::new("cmd"));
    let console = File::options().read(true).write(true).open("CONIN$").unwrap();
    let original = mode_of(&console);
    let fixture = Fixture::new();
    let command = ["sh", "-c", &fixture.script("echo run >> $LOG")];
    let mut watch = fixture.watch_with_input(console.try_clone().unwrap(), &["--summary"], &command);
    watch.wait_for_output("press Enter to run again");
    wait_until("single keys", || mode_of(&console) & ENABLE_LINE_INPUT == 0);
    fixture.wait_for_runs(1);
    watch.wait_for_output("command ended");

    press(&console, "\r");
    fixture.wait_for_runs(2);
    press(&console, "p");
    watch.wait_for_output("paused");
    fixture.write("a.txt", "");
    fixture.assert_no_more_runs(2);
    press(&console, "xP");
    wait_until("the end of three runs", || watch.output().matches("command ended").count() == 3);
    press(&console, "h");
    watch.wait_for_output("p      pause");
    press(&console, "q");
    assert_eq!(watch.wait_for_exit(), Some(0));
    watch.wait_for_output("last 3 runs");
    assert_eq!(mode_of(&console), original);
}

fn mode_of(console: &File) -> CONSOLE_MODE {
    let mut mode = 0;
    // SAFETY: the console is open and `mode` outlives the call.
    assert_ne!(unsafe { GetConsoleMode(console.as_raw_handle(), &mut mode) }, 0);
    mode
}

fn press(console: &File, keys: &str) {
    let records: Vec<INPUT_RECORD> = keys.encode_utf16().map(key_record).collect();
    let mut written = 0;
    // SAFETY: the pointer and the length describe `records`, and `written` outlives the call.
    let result = unsafe {
        WriteConsoleInputW(
            console.as_raw_handle(),
            records.as_ptr(),
            records.len().try_into().unwrap(),
            &mut written,
        )
    };
    assert_ne!(result, 0, "{}", std::io::Error::last_os_error());
}

fn key_record(character: u16) -> INPUT_RECORD {
    let key = KEY_EVENT_RECORD {
        bKeyDown: 1,
        wRepeatCount: 1,
        wVirtualKeyCode: 0,
        wVirtualScanCode: 0,
        uChar: KEY_EVENT_RECORD_0 { UnicodeChar: character },
        dwControlKeyState: 0,
    };
    INPUT_RECORD { EventType: KEY_EVENT as u16, Event: INPUT_RECORD_0 { KeyEvent: key } }
}
