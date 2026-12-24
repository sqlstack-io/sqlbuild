//! `slice_listed_from`: when the Recall delivery listings that read a run's daily slice begin.

use chrono::{DateTime, TimeDelta, Utc};

use crate::run_core::runs::constants::{RECALL_DELIVERY_SLICE_SECONDS, RECALL_DELIVERY_SLICES};

/// When the listings of the day starting at `day` that read the slice holding a run that ended at `ended_at` as the one before their own begin, for listings that start `span` back.
pub(crate) fn slice_listed_from(
    ended_at: DateTime<Utc>,
    span: TimeDelta,
    day: DateTime<Utc>,
) -> Option<DateTime<Utc>> {
    let width: i64 = ((span + TimeDelta::days(1)) / RECALL_DELIVERY_SLICES).num_milliseconds();
    let slice: i64 = (ended_at - day.checked_sub_signed(span)?).num_milliseconds() / width.max(1);
    day.checked_add_signed(TimeDelta::seconds(
        i64::from(RECALL_DELIVERY_SLICE_SECONDS) * (slice + 1),
    ))
}
