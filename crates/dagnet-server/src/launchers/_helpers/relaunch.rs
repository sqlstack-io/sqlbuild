use crate::launchers::models::{LaunchRetry, Relaunch};
use std::time::{Duration, Instant};
impl Relaunch {
    #[must_use]
    pub fn new(launch: u32, bearer: String) -> Self {
        let now = Instant::now();
        Self {
            launch,
            failed_attempts: 0,
            first_failed: now,
            next_at: now,
            bearer,
            reason: String::new(),
        }
    }
    /// Record an unanswered attempt. Return the durable retry event and delay unless the next launch exceeds either limit.
    pub fn failed(&mut self, retry: &LaunchRetry, reason: String) -> Option<(String, Duration)> {
        let now = Instant::now();
        self.failed_attempts += 1;
        self.reason = reason;
        let wait = retry.wait(self.failed_attempts);
        let failed_attempts = self.failed_attempts;
        let event: String = match self.launch {
            1 => format!("launch-retrying-{failed_attempts}"),
            launch => format!("launch-{launch}-retrying-{failed_attempts}"),
        };
        let exhausted = failed_attempts >= retry.max_attempts
            || (self.first_failed.elapsed() + wait).as_secs_f64() > retry.max_elapsed_seconds;
        if exhausted {
            return None;
        }
        self.next_at = now + wait;
        Some((event, wait))
    }
}
