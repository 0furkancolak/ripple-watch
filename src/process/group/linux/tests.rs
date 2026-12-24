use super::*;

fn stat(name: &str, state: &str, thread_count: u32) -> String {
    format!("42 ({name}) {state} 1 40 40 0 -1 0 0 0 0 0 0 0 0 0 20 0 {thread_count} 0 100")
}

#[test]
fn command_names_with_parentheses_are_parsed() {
    let process = ProcessStat::parse(&stat("odd) Z 9 (name", "S", 1)).unwrap();
    assert_eq!(process.group, 40);
    assert!(process.is_running());
}

#[test]
fn zombies_do_not_run() {
    let process = ProcessStat::parse(&stat("sh", "Z", 1)).unwrap();
    assert!(!process.is_running());
}

#[test]
fn an_ended_main_thread_does_not_hide_the_others() {
    let process = ProcessStat::parse(&stat("server", "Z", 2)).unwrap();
    assert!(process.is_running());
}

#[test]
fn unexpected_content_is_skipped() {
    assert!(ProcessStat::parse("").is_none());
    assert!(ProcessStat::parse("42 (sh) S 1").is_none());
}

#[test]
fn the_current_group_is_running() {
    // SAFETY: getpgrp has no preconditions.
    let own_group = unsafe { libc::getpgrp() };
    assert!(group_has_running_member(own_group));
}
