//! `previous_slice`: the slice of run ends a Recall delivery listing read before its own, placed from its report.

use chrono::{DateTime, TimeDelta, Timelike, Utc};

use crate::run_core::runs::constants::{RECALL_DELIVERY_SLICE_SECONDS, RECALL_DELIVERY_SLICES};

/// The slice of run ends a listing from `since` read before its own when its report arrived at `reported_at`, up to its reply bound after the listing began; `None` in the day's first slice, which the day before read, or outside the calendar.
pub(crate) fn previous_slice(
    reported_at: DateTime<Utc>,
    since: DateTime<Utc>,
) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    let time_of_day: u32 = reported_at.num_seconds_from_midnight();
    let slice: i32 = i32::try_from(time_of_day / RECALL_DELIVERY_SLICE_SECONDS)
        .unwrap_or(RECALL_DELIVERY_SLICES - 1);
    (slice > 0).then_some(())?;
    let day_since: DateTime<Utc> =
        since.checked_sub_signed(TimeDelta::seconds(i64::from(time_of_day)))?;
    let width: TimeDelta = (reported_at - since + TimeDelta::days(1)) / RECALL_DELIVERY_SLICES;
    Some((
        day_since.checked_add_signed(width * (slice - 1))?,
        day_since.checked_add_signed(width * slice)?,
    ))
}
