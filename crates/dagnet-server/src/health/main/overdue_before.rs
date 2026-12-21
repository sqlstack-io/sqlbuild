use chrono::{DateTime, TimeDelta, Utc};
/// A tick exactly on the boundary is still on time.
#[must_use]
pub fn overdue_before(now: DateTime<Utc>) -> DateTime<Utc> {
    now - TimeDelta::seconds(30)
}
