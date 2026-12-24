use super::*;

const QUIET: Duration = Duration::from_millis(100);

fn after(start: Instant, milliseconds: u64) -> Instant {
    start + Duration::from_millis(milliseconds)
}

#[test]
fn nothing_is_pending_without_a_change() {
    let debounce = Debounce::new(QUIET);
    assert!(!debounce.is_pending());
    assert_eq!(debounce.remaining(Instant::now()), None);
}

#[test]
fn every_change_restarts_the_quiet_period() {
    let start = Instant::now();
    let mut debounce = Debounce::new(QUIET);
    debounce.record(start);
    debounce.record(after(start, 80));

    let remaining = debounce.remaining(after(start, 100));
    assert_eq!(remaining, Some(Duration::from_millis(80)));
    assert_eq!(debounce.remaining(after(start, 180)), Some(Duration::ZERO));
}

#[test]
fn endless_changes_cannot_postpone_forever() {
    let start = Instant::now();
    let mut debounce = Debounce::new(QUIET);
    for step in 0..=20 {
        debounce.record(after(start, step * 50));
    }
    assert_eq!(debounce.remaining(after(start, 1000)), Some(Duration::ZERO));
}

#[test]
fn clear_forgets_the_burst() {
    let mut debounce = Debounce::new(QUIET);
    debounce.record(Instant::now());
    debounce.clear();
    assert!(!debounce.is_pending());
}
