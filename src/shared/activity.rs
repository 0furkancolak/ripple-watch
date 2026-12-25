//! Remembers when which command was active, because the command of one rule may cause the changes
//! that start another one.

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Instant, SystemTime};

use crate::start_mark;

pub struct Activity {
    rules: Mutex<Vec<State>>,
}

#[derive(Clone, Default)]
struct State {
    started: Option<Instant>,
    is_active: bool,
    /// The latest moment at which something of an earlier run was still active.
    active_until: Option<SystemTime>,
}

impl Activity {
    pub fn new(count: usize) -> Self {
        Self { rules: Mutex::new(vec![State::default(); count]) }
    }

    pub fn start(&self, index: usize) {
        self.change(index, |state| {
            state.started = Some(Instant::now());
            state.is_active = true;
        });
    }

    pub fn end(&self, index: usize) {
        self.change(index, |state| {
            state.is_active = false;
            state.active_until = Some(SystemTime::now());
        });
    }

    /// The latest start among the commands that were active when the path changed, even if that is
    /// reported late. `None` means that no command can have changed it.
    pub fn latest_start_before_change_of(&self, path: &Path) -> Option<Instant> {
        let change_time = start_mark::change_time(path);
        let was_active = |state: &State| {
            state.is_active
                || change_time.is_some_and(|change| state.active_until.is_some_and(|end| change <= end))
        };
        self.lock().iter().filter(|state| was_active(state)).filter_map(|state| state.started).max()
    }

    pub fn is_any_active(&self) -> bool {
        self.lock().iter().any(|state| state.is_active)
    }

    fn lock(&self) -> MutexGuard<'_, Vec<State>> {
        self.rules.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, index: usize, change: impl FnOnce(&mut State)) {
        change(&mut self.lock()[index]);
    }
}
