//! Turns a burst of changes into a single moment to act on.

use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

/// A file that never stops changing may delay the rerun by this many quiet periods at most.
const MAX_QUIET_PERIODS: u32 = 10;

pub struct Debounce {
    quiet: Duration,
    burst: Option<Burst>,
}

struct Burst {
    first: Instant,
    last: Instant,
}

impl Debounce {
    pub fn new(quiet: Duration) -> Self {
        Self { quiet, burst: None }
    }

    pub fn record(&mut self, now: Instant) {
        let first = self.burst.as_ref().map_or(now, |burst| burst.first);
        self.burst = Some(Burst { first, last: now });
    }

    pub fn is_pending(&self) -> bool {
        self.burst.is_some()
    }

    pub fn clear(&mut self) {
        self.burst = None;
    }

    /// Time left until the burst counts as settled, or `None` without a pending change.
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        let burst = self.burst.as_ref()?;
        let settled = burst.last + self.quiet;
        let latest = burst.first + self.quiet * MAX_QUIET_PERIODS;
        Some(settled.min(latest).saturating_duration_since(now))
    }
}
