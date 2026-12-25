//! What the rules have to know about each other.

mod activity;
mod turns;

pub use activity::Activity;
pub use turns::{TurnState, Turns};

use crate::rule::{Order, Plan};

pub struct Shared {
    pub activity: Activity,
    pub turns: Turns,
    pub shows_summary: bool,
}

/// One rule's access to the shared state.
#[derive(Clone, Copy)]
pub struct Member<'a> {
    pub index: usize,
    pub shared: &'a Shared,
}

impl Shared {
    pub fn new(plan: &Plan) -> Self {
        let first_states = plan.rules.iter().map(|rule| match rule.waits_for_first_change() {
            true => TurnState::Idle,
            false => TurnState::Waiting,
        });
        let turns = match plan.order {
            Order::Parallel => Turns::unlimited(),
            Order::Sequential => Turns::one_at_a_time(first_states.collect()),
        };
        Self { activity: Activity::new(plan.rules.len()), turns, shows_summary: plan.options.summary }
    }
}

impl Member<'_> {
    pub fn set_active(&self) {
        self.shared.activity.start(self.index);
    }

    pub fn set_inactive(&self) {
        self.shared.activity.end(self.index);
    }

    pub fn try_take_turn(&self) -> bool {
        self.shared.turns.try_take(self.index)
    }

    pub fn update_turn(&self, state: TurnState) {
        self.shared.turns.update(self.index, state);
    }
}
