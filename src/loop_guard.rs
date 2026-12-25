//! Notices a command that restarts itself by changing a watched file, and slows it down.
//!
//! A single change cannot tell who made it. A loop shows in the repetition: run after run is
//! disturbed at about the same time after its start. The next run is then held back while nothing
//! else runs. A change during that pause cannot come from the command, so it proves that a user is
//! at work and ends the slowdown. Silence confirms the loop, and the pause doubles.

use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[cfg(test)]
mod tests;

/// Disturbed runs in a row that count as a loop when one path is part of all of them.
const ROUNDS_WITH_COMMON_PATH: usize = 6;
/// The same without a common path, for commands that create differently named files.
const ROUNDS_WITH_ANY_PATH: usize = 10;
const MAX_PATHS_PER_ROUND: usize = 100;

const FIRST_PAUSE: Duration = Duration::from_secs(1);
const MAX_PAUSE: Duration = Duration::from_secs(30);

/// Allowed spread between the earliest and the latest disturbance, on top of a tenth of the earliest.
/// Programs repeat themselves this closely, people hardly ever do.
const TIMING_TOLERANCE: Duration = Duration::from_millis(100);

#[derive(Default)]
pub struct LoopGuard {
    current: Round,
    rounds: VecDeque<Round>,
    pauses: u32,
}

/// The changes made while one run was active.
#[derive(Default)]
struct Round {
    first_change_after: Duration,
    paths: BTreeSet<PathBuf>,
}

#[derive(Debug, PartialEq)]
pub struct Slowdown {
    pub pause: Duration,
    pub certainty: Certainty,
    pub cause: Cause,
}

#[derive(Debug, PartialEq)]
pub enum Certainty {
    /// The first pause only tests the suspicion.
    Suspected,
    Confirmed,
}

#[derive(Debug, PartialEq)]
pub enum Cause {
    SamePath(PathBuf),
    /// The paths differ from run to run, this is the latest.
    ChangingPaths(PathBuf),
}

impl LoopGuard {
    /// Notes a change that happened during a run, `after` its start.
    pub fn record(&mut self, path: &Path, after: Duration) {
        if self.current.paths.is_empty() {
            self.current.first_change_after = after;
        }
        if self.current.paths.len() < MAX_PATHS_PER_ROUND {
            self.current.paths.insert(path.to_path_buf());
        }
    }

    /// True if a change of these paths fits the suspicion, so that it says nothing new.
    pub fn suspects(&self, paths: &[PathBuf]) -> bool {
        let is_known = |path| self.rounds.iter().any(|round| round.paths.contains(path));
        match self.find_cause() {
            Some(Cause::SamePath(_)) => paths.iter().all(is_known),
            Some(Cause::ChangingPaths(_)) => true,
            None => false,
        }
    }

    /// Call when the changes since the start do not lead to another run.
    pub fn forget_current_round(&mut self) {
        self.current = Round::default();
    }

    /// Call when the command is certainly not the reason for the next run.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Call before every restart. Returns how to hold it back if the command looks like a loop.
    pub fn finish_round(&mut self) -> Option<Slowdown> {
        let round = std::mem::take(&mut self.current);
        if round.paths.is_empty() {
            self.reset();
            return None;
        }
        self.rounds.push_back(round);
        if self.rounds.len() > ROUNDS_WITH_ANY_PATH {
            self.rounds.pop_front();
        }
        let Some(cause) = self.find_cause() else {
            self.pauses = 0;
            return None;
        };
        let certainty = if self.pauses == 0 { Certainty::Suspected } else { Certainty::Confirmed };
        let pause = FIRST_PAUSE.saturating_mul(2_u32.saturating_pow(self.pauses)).min(MAX_PAUSE);
        self.pauses = self.pauses.saturating_add(1);
        Some(Slowdown { pause, certainty, cause })
    }

    fn find_cause(&self) -> Option<Cause> {
        self.common_path()
            .map(Cause::SamePath)
            .or_else(|| self.latest_of_changing_paths().map(Cause::ChangingPaths))
    }

    fn common_path(&self) -> Option<PathBuf> {
        let rounds = self.latest_rounds(ROUNDS_WITH_COMMON_PATH)?;
        let (last, earlier) = rounds.split_last()?;
        last.paths.iter().find(|path| earlier.iter().all(|round| round.paths.contains(*path))).cloned()
    }

    fn latest_of_changing_paths(&self) -> Option<PathBuf> {
        self.latest_rounds(ROUNDS_WITH_ANY_PATH)?.last()?.paths.first().cloned()
    }

    /// The latest `count` rounds, if there are that many and their timing is that of a program.
    fn latest_rounds(&self, count: usize) -> Option<Vec<&Round>> {
        let first = self.rounds.len().checked_sub(count)?;
        let rounds: Vec<&Round> = self.rounds.range(first..).collect();
        let times = || rounds.iter().map(|round| round.first_change_after);
        let (earliest, latest) = (times().min()?, times().max()?);
        (latest <= earliest + earliest / 10 + TIMING_TOLERANCE).then_some(rounds)
    }
}
