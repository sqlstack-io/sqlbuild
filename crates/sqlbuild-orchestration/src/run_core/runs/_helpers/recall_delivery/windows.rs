//! The ranges of run ends a Recall delivery listing reads.

use chrono::{DateTime, TimeDelta, Timelike, Utc};

use crate::run_core::runs::constants::{
    RECALL_DELIVERY_PRUNE_EDGE_HOURS, RECALL_DELIVERY_PRUNE_LAG_HOURS,
    RECALL_DELIVERY_RECENT_HOURS, RECALL_DELIVERY_SLICE_SECONDS, RECALL_DELIVERY_SLICES,
};

/// A range of run ends, from its start up to its end when it has one.
pub(crate) type EndedRange = (DateTime<Utc>, Option<DateTime<Utc>>);

/// How long before the slice before its own a listing starts reading: twice the time its report may take to arrive, so the report places that slice whenever the listing began.
const SLICE_LEAD_SECONDS: i64 = 2 * RECALL_DELIVERY_SLICE_SECONDS as i64;

/// The disjoint ranges, earliest first, of the runs that ended since `since` which a listing at `listed_at` reads: all of them without `run_log_days`, or when a request names a time the calendar cannot step from; with it, those that ended in the last hours, the slice the time of day picks of the run ends the day's listings cover with the slice before it, and those near the server's run log cutoff. The day's slices split the ends from its first listing's `since` to its end, so each run in the store's retention falls in one slice a day, which the next listing also reads when one is late or skipped.
pub(crate) fn listed_ranges(
    listed_at: DateTime<Utc>,
    since: DateTime<Utc>,
    run_log_days: Option<u16>,
) -> Vec<EndedRange> {
    run_log_days
        .and_then(|days| rolling_ranges(listed_at, since, days))
        .unwrap_or_else(|| vec![(since, None)])
}

/// The rolling ranges of a listing at `listed_at` under the server's `run_log_days`, or `None` when one of their bounds falls outside the calendar.
fn rolling_ranges(
    listed_at: DateTime<Utc>,
    since: DateTime<Utc>,
    run_log_days: u16,
) -> Option<Vec<EndedRange>> {
    let time_of_day: u32 = listed_at.num_seconds_from_midnight();
    let slice: i32 = i32::try_from(time_of_day / RECALL_DELIVERY_SLICE_SECONDS)
        .unwrap_or(RECALL_DELIVERY_SLICES - 1);
    let day_since: DateTime<Utc> =
        since.checked_sub_signed(TimeDelta::seconds(i64::from(time_of_day)))?;
    let width: TimeDelta = (listed_at - since + TimeDelta::days(1)) / RECALL_DELIVERY_SLICES;
    let cutoff: DateTime<Utc> =
        listed_at.checked_sub_signed(TimeDelta::days(i64::from(run_log_days)))?;
    let mut ranges: Vec<EndedRange> = vec![
        (
            since
                .max(listed_at.checked_sub_signed(TimeDelta::hours(RECALL_DELIVERY_RECENT_HOURS))?),
            None,
        ),
        (
            since.max(day_since.checked_add_signed(
                width * (slice - 1) - TimeDelta::seconds(SLICE_LEAD_SECONDS),
            )?),
            Some(day_since.checked_add_signed(width * (slice + 1))?),
        ),
        (
            since
                .max(cutoff.checked_sub_signed(TimeDelta::hours(RECALL_DELIVERY_PRUNE_LAG_HOURS))?),
            Some(cutoff.checked_add_signed(TimeDelta::hours(RECALL_DELIVERY_PRUNE_EDGE_HOURS))?),
        ),
    ];
    ranges.retain(|(start, end)| end.is_none_or(|end| end > *start));
    ranges.sort_by_key(|(start, _)| *start);
    Some(ranges.into_iter().fold(Vec::new(), merged))
}

/// `ranges` with `range` added, joined to the last one when they touch.
fn merged(mut ranges: Vec<EndedRange>, range: EndedRange) -> Vec<EndedRange> {
    match ranges.last_mut() {
        Some(last) if last.1.is_none_or(|end| end >= range.0) => {
            last.1 = last.1.zip(range.1).map(|(left, right)| left.max(right));
        }
        _ => ranges.push(range),
    }
    ranges
}
