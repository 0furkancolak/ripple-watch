//! Lets one command run at a time, in the order of the rules.

use std::sync::{Mutex, PoisonError};

#[cfg(test)]
mod tests;

pub struct Turns {
    /// `None` if the rules do not wait for each other.
    states: Option<Mutex<Vec<TurnState>>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TurnState {
    Idle,
    /// Has seen a change and will start soon. Later rules let it go first.
    Waiting,
    Running,
}

impl Turns {
    pub fn unlimited() -> Self {
        Self { states: None }
    }

    pub fn one_at_a_time(first_states: Vec<TurnState>) -> Self {
        Self { states: Some(Mutex::new(first_states)) }
    }

    /// Marks the rule as running if it may start now.
    pub fn try_take(&self, index: usize) -> bool {
        let Some(states) = &self.states else {
            return true;
        };
        let mut states = states.lock().unwrap_or_else(PoisonError::into_inner);
        let is_free = states.iter().all(|state| *state != TurnState::Running);
        let is_first = states[..index].iter().all(|state| *state == TurnState::Idle);
        if is_free && is_first {
            states[index] = TurnState::Running;
        }
        is_free && is_first
    }

    /// True if an earlier rule cannot start because of this one.
    pub fn is_in_the_way(&self, index: usize) -> bool {
        let Some(states) = &self.states else {
            return false;
        };
        let states = states.lock().unwrap_or_else(PoisonError::into_inner);
        states[index] == TurnState::Running && states[..index].contains(&TurnState::Waiting)
    }

    pub fn update(&self, index: usize, state: TurnState) {
        if let Some(states) = &self.states {
            states.lock().unwrap_or_else(PoisonError::into_inner)[index] = state;
        }
    }
}
