use std::fs;
use std::path::Path;

use super::*;
use crate::output::Style;

const LONG_GRACE: Duration = Duration::from_secs(20);
const SHORT_GRACE: Duration = Duration::from_millis(200);

fn direct_sinks() -> Sinks {
    Style::Direct.open().unwrap().0
}

/// Git brings `sh` along on Windows.
fn sh(script: &str) -> CommandLine {
    CommandLine { program: "sh".into(), arguments: vec!["-c".into(), script.into()] }
}

fn start_shell(script: &str) -> Run {
    Run::start(&sh(script), &[], direct_sinks()).unwrap()
}

fn wait_for_file(path: &Path) {
    let deadline = Instant::now() + LONG_GRACE;
    while !path.exists() {
        assert!(Instant::now() < deadline, "{path:?} never appeared");
        thread::sleep(POLL_INTERVAL);
    }
}

fn wait_for_exit(run: &mut Run) -> ExitStatus {
    let deadline = Instant::now() + LONG_GRACE;
    loop {
        if let Some(status) = run.take_exit_status().unwrap() {
            return status;
        }
        assert!(Instant::now() < deadline, "the command never ended");
        thread::sleep(POLL_INTERVAL);
    }
}

#[test]
fn exit_status_is_returned_once() {
    let mut run = start_shell("exit 3");

    assert_eq!(wait_for_exit(&mut run).code(), Some(3));
    assert!(run.take_exit_status().unwrap().is_none());
    assert!(run.wait_until_gone(LONG_GRACE));
}

#[cfg(unix)]
#[test]
fn a_cooperative_command_is_terminated_without_waiting_for_the_grace_period() {
    let started = Instant::now();
    let outcome = start_shell("sleep 60 & sleep 60").stop(Signal::TERM, LONG_GRACE);

    assert_eq!(outcome, StopOutcome::Terminated);
    assert!(started.elapsed() < LONG_GRACE);
}

#[cfg(unix)]
#[test]
fn a_command_that_ignores_sigterm_is_killed_after_the_grace_period() {
    let directory = tempfile::tempdir().unwrap();
    let ready = directory.path().join("ready");
    let run = start_shell(&format!("trap '' TERM; touch '{}'; while :; do sleep 1; done", ready.display()));
    wait_for_file(&ready);

    let started = Instant::now();
    assert_eq!(run.stop(Signal::TERM, SHORT_GRACE), StopOutcome::Killed);
    assert!(started.elapsed() >= SHORT_GRACE);
}

#[cfg(unix)]
#[test]
fn background_processes_are_stopped_after_the_leader_exited() {
    let mut run = start_shell("sleep 60 &");
    wait_for_exit(&mut run);

    assert!(!run.is_gone());
    assert_eq!(run.stop(Signal::TERM, LONG_GRACE), StopOutcome::Terminated);
}

#[test]
fn a_dropped_run_leaves_nothing_behind() {
    let directory = tempfile::tempdir().unwrap();
    let late = directory.path().join("late");
    drop(start_shell(&format!("sleep 1; touch '{}'", late.display())));

    thread::sleep(Duration::from_millis(1300));
    assert!(!fs::exists(late).unwrap());
}

#[test]
fn a_missing_program_is_an_error() {
    let command = CommandLine { program: "/no/such/program".into(), arguments: Vec::new() };
    assert!(Run::start(&command, &[], direct_sinks()).is_err());
}

#[test]
fn variables_are_set_and_removed() {
    // The `sh` of Git brings a missing HOME back.
    let removed = if cfg!(windows) { "OS" } else { "HOME" };
    assert!(std::env::var_os(removed).is_some());
    let environment = [("ADDED", Some("yes".into())), (removed, None)];
    let script = format!("test \"$ADDED\" = yes && test -z \"${{{removed}+set}}\"");
    let mut run = Run::start(&sh(&script), &environment, direct_sinks()).unwrap();
    assert!(wait_for_exit(&mut run).success());
}

#[cfg(windows)]
mod on_windows {
    use super::*;

    /// Goes on after Ctrl+Break.
    const STUBBORN: &str = "ping -n 60 127.0.0.1 > nul";

    #[test]
    fn ctrl_break_ends_a_command_without_waiting_for_the_grace_period() {
        let directory = tempfile::tempdir().unwrap();
        let ready = directory.path().join("ready");
        let script = format!("import time; open(r'{}', 'w'); time.sleep(60)", ready.display());
        let python = CommandLine { program: "python".into(), arguments: vec!["-c".into(), script.into()] };
        let run = Run::start(&python, &[], direct_sinks()).unwrap();
        wait_for_file(&ready);

        let started = Instant::now();
        assert_eq!(run.stop(Signal::TERM, LONG_GRACE), StopOutcome::Terminated);
        assert!(started.elapsed() < LONG_GRACE);
    }

    #[test]
    fn a_command_that_ignores_ctrl_break_is_killed_after_the_grace_period() {
        let run = Run::start(&CommandLine::shell(STUBBORN), &[], direct_sinks()).unwrap();
        thread::sleep(Duration::from_secs(1));

        let started = Instant::now();
        assert_eq!(run.stop(Signal::TERM, SHORT_GRACE), StopOutcome::Killed);
        assert!(started.elapsed() >= SHORT_GRACE);
    }

    #[test]
    fn background_processes_are_stopped_after_the_command_ended() {
        let script = format!("start /b {STUBBORN}");
        let mut run = Run::start(&CommandLine::shell(&script), &[], direct_sinks()).unwrap();
        wait_for_exit(&mut run);

        assert!(!run.is_gone());
        assert_eq!(run.stop(Signal::KILL, LONG_GRACE), StopOutcome::Terminated);
    }
}
