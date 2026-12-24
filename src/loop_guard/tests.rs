use super::*;

const SHORTLY: Duration = Duration::from_millis(50);

/// Plays runs that are all disturbed at `after` by the path that `name` returns for them.
fn play(guard: &mut LoopGuard, rounds: usize, after: Duration, name: impl Fn(usize) -> String) {
    for number in 0..rounds {
        guard.record(Path::new(&name(number)), after);
        assert_eq!(guard.finish_round(), None, "round {number}");
    }
}

fn disturb(guard: &mut LoopGuard, path: &str, after: Duration) -> Option<Slowdown> {
    guard.record(Path::new(path), after);
    guard.finish_round()
}

#[test]
fn a_repeated_path_is_suspected_first_and_then_confirmed_with_growing_pauses() {
    let mut guard = LoopGuard::default();
    play(&mut guard, ROUNDS_WITH_COMMON_PATH - 1, SHORTLY, |_| "state".into());

    let slowdowns: Vec<Slowdown> = (0..7).map(|_| disturb(&mut guard, "state", SHORTLY).unwrap()).collect();
    let pauses: Vec<u64> = slowdowns.iter().map(|slowdown| slowdown.pause.as_secs()).collect();
    assert_eq!(pauses, [1, 2, 4, 8, 16, 30, 30]);
    assert_eq!(slowdowns[0].certainty, Certainty::Suspected);
    assert_eq!(slowdowns[1].certainty, Certainty::Confirmed);
    assert_eq!(slowdowns[1].cause, Cause::SamePath("state".into()));
}

#[test]
fn changing_paths_need_more_rounds() {
    let mut guard = LoopGuard::default();
    play(&mut guard, ROUNDS_WITH_ANY_PATH - 1, SHORTLY, |number| format!("out{number}"));

    let slowdown = disturb(&mut guard, "out-last", SHORTLY).unwrap();
    assert_eq!(slowdown.cause, Cause::ChangingPaths("out-last".into()));
}

#[test]
fn irregular_changes_are_those_of_a_user() {
    let mut guard = LoopGuard::default();
    for seconds in [3, 40, 9, 120, 5, 17, 2, 60, 8, 31, 4, 90] {
        assert_eq!(disturb(&mut guard, "main.rs", Duration::from_secs(seconds)), None);
    }
}

#[test]
fn an_undisturbed_run_and_a_reset_start_over() {
    let mut guard = LoopGuard::default();
    play(&mut guard, ROUNDS_WITH_COMMON_PATH - 1, SHORTLY, |_| "state".into());
    assert_eq!(guard.finish_round(), None);

    play(&mut guard, ROUNDS_WITH_COMMON_PATH - 1, SHORTLY, |_| "state".into());
    guard.reset();
    play(&mut guard, ROUNDS_WITH_COMMON_PATH - 1, SHORTLY, |_| "state".into());
}

#[test]
fn slow_commands_may_vary_in_proportion() {
    let mut guard = LoopGuard::default();
    let times = [20_000, 21_500, 20_700, 21_900, 20_300].map(Duration::from_millis);
    for time in times {
        assert_eq!(disturb(&mut guard, "report", time), None);
    }
    assert!(disturb(&mut guard, "report", Duration::from_secs(21)).is_some());
}

#[test]
fn a_user_with_a_steady_rhythm_is_not_a_loop() {
    let mut guard = LoopGuard::default();
    for milliseconds in
        [10_000, 12_000, 15_000, 11_000, 14_000, 10_500, 1_100, 1_500, 900, 1_300, 1_000, 1_400]
    {
        let time = Duration::from_millis(milliseconds);
        assert_eq!(disturb(&mut guard, "main.rs", time), None, "{time:?}");
    }
}
