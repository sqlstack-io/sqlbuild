use std::time::Duration;
use tokio::time::{Interval, MissedTickBehavior};
/// The location's 250 ms turn; a slow turn skips missed ticks instead of bursting.
#[must_use]
pub fn location_clock() -> Interval {
    let mut clock = tokio::time::interval(Duration::from_millis(250));
    clock.set_missed_tick_behavior(MissedTickBehavior::Skip);
    clock
}
