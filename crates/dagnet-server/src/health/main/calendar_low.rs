use chrono::{DateTime, TimeDelta, Utc};
use dagnet_control::scheduler::models::Schedule;
#[must_use]
/// A calendar is low when its last date is at most a day away; gives when it refreshes and its last date.
pub fn calendar_low(
    schedule: &Schedule,
    now: DateTime<Utc>,
) -> Option<(DateTime<Utc>, Option<DateTime<Utc>>)> {
    let Schedule::Calendar { times, refresh_at } = schedule else {
        return None;
    };
    let last: Option<DateTime<Utc>> = times.last().copied();
    last.is_none_or(|last| last <= now + TimeDelta::days(1))
        .then_some((*refresh_at, last))
}
