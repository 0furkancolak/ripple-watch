use std::os::unix::process::ExitStatusExt;
use std::process::ExitStatus;

use super::*;

fn history(milliseconds: &[u64]) -> History {
    let mut history = History::default();
    for duration in milliseconds {
        history.add(Outcome::Exited(ExitStatus::from_raw(0)), Duration::from_millis(*duration));
    }
    history
}

#[test]
fn failures_are_counted_and_have_no_duration_without_a_start() {
    assert_eq!(History::default().describe(), "no run has ended yet");
    let mut history = history(&[100]);
    history.add(Outcome::NotStarted, Duration::ZERO);
    history.add(Outcome::TimedOut, Duration::from_millis(100));
    assert_eq!(history.describe(), "last 3 runs: 1 ok, 2 failed; median 100.0ms");
}

#[test]
fn only_the_latest_runs_count() {
    let history = history(&[1; 50]);
    assert!(history.describe().starts_with("last 20 runs"));
}

#[test]
fn the_trend_needs_a_clear_difference() {
    assert!(!history(&[100, 900, 900]).describe().contains("getting"));
    assert!(history(&[1000, 1100, 1050, 1100]).describe().ends_with("steady"));
    assert!(history(&[1, 1, 9, 9]).describe().ends_with("steady"));
    let slower = history(&[1000, 1000, 2000, 2000]).describe();
    assert!(slower.ends_with("getting slower, 1.0s before and 2.0s now"), "{slower}");
    assert!(history(&[2000, 2000, 1000, 1000]).describe().contains("getting faster"));
}
