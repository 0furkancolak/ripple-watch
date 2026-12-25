use super::*;

#[test]
fn earlier_rules_go_first_and_nobody_overlaps() {
    let turns = Turns::one_at_a_time(vec![TurnState::Waiting; 3]);
    assert!(!turns.try_take(1));
    assert!(turns.try_take(0));
    assert!(!turns.try_take(1));
    turns.update(0, TurnState::Idle);
    assert!(!turns.try_take(2));
    assert!(turns.try_take(1));
}

#[test]
fn a_waiting_rule_lets_a_running_later_one_finish() {
    let turns = Turns::one_at_a_time(vec![TurnState::Idle; 2]);
    assert!(turns.try_take(1));
    assert!(!turns.is_in_the_way(1));
    turns.update(0, TurnState::Waiting);
    assert!(!turns.try_take(0));
    assert!(turns.is_in_the_way(1) && !turns.is_in_the_way(0));
    turns.update(1, TurnState::Waiting);
    assert!(!turns.try_take(1));
    assert!(turns.try_take(0));
}

#[test]
fn parallel_rules_never_wait() {
    let turns = Turns::unlimited();
    turns.update(7, TurnState::Running);
    assert!(turns.try_take(0) && turns.try_take(1));
}
