//! Sums the latest runs up.

use std::collections::VecDeque;
use std::time::Duration;

use crate::outcome::Outcome;

#[cfg(test)]
mod tests;

const MAX_RUNS: usize = 20;
/// Fewer runs say nothing about a trend.
const MIN_RUNS_FOR_TREND: usize = 4;
/// Smaller differences are chance.
const TREND_THRESHOLD_PERCENT: u32 = 20;
const TREND_THRESHOLD: Duration = Duration::from_millis(50);

#[derive(Default)]
pub struct History {
    runs: VecDeque<FinishedRun>,
}

struct FinishedRun {
    outcome: Outcome,
    duration: Duration,
}

impl History {
    /// Only for runs that were not cut short.
    pub fn add(&mut self, outcome: Outcome, duration: Duration) {
        if self.runs.len() == MAX_RUNS {
            self.runs.pop_front();
        }
        self.runs.push_back(FinishedRun { outcome, duration });
    }

    pub fn latest_outcome(&self) -> Option<Outcome> {
        self.runs.back().map(|run| run.outcome)
    }

    pub fn describe(&self) -> String {
        if self.runs.is_empty() {
            return "no run has ended yet".into();
        }
        let count = self.runs.len();
        let successes = self.runs.iter().filter(|run| run.outcome.is_success()).count();
        let mut text = format!("last {count} runs: {successes} ok, {} failed", count - successes);
        let durations = self.durations();
        if let Some(median) = median(&durations) {
            text += &format!("; median {median:.1?}");
        }
        if let Some(trend) = describe_trend(&durations) {
            text += &format!("; {trend}");
        }
        text
    }

    /// A program that could not be started took no time.
    fn durations(&self) -> Vec<Duration> {
        self.runs.iter().filter(|run| run.outcome != Outcome::NotStarted).map(|run| run.duration).collect()
    }
}

/// Compares the older half with the newer one.
fn describe_trend(durations: &[Duration]) -> Option<String> {
    if durations.len() < MIN_RUNS_FOR_TREND {
        return None;
    }
    let (older, newer) = durations.split_at(durations.len() / 2);
    let (before, after) = (median(older)?, median(newer)?);
    let threshold = (before.min(after) * TREND_THRESHOLD_PERCENT / 100).max(TREND_THRESHOLD);
    let trend = if after > before + threshold {
        "slower"
    } else if before > after + threshold {
        "faster"
    } else {
        return Some("steady".into());
    };
    Some(format!("getting {trend}, {before:.1?} before and {after:.1?} now"))
}

fn median(durations: &[Duration]) -> Option<Duration> {
    let mut sorted = durations.to_vec();
    sorted.sort();
    sorted.get(sorted.len() / 2).copied()
}
