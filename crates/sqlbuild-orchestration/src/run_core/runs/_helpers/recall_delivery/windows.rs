//! The ranges of run ends a Recall delivery listing reads.

use chrono::{DateTime, TimeDelta, Timelike, Utc};

use crate::run_core::runs::constants::{
    RECALL_DELIVERY_PRUNE_EDGE_HOURS, RECALL_DELIVERY_RECENT_HOURS, RECALL_DELIVERY_SLICES,
};

/// A range of run ends, from its start up to its end when it has one.
pub(crate) type EndedRange = (DateTime<Utc>, Option<DateTime<Utc>>);

/// Seconds of the day each slice of the store's retention is read for.
const SLICE_SECONDS: u32 = 86_400 / RECALL_DELIVERY_SLICES as u32;

/// The disjoint ranges, earliest first, of the runs that ended since `since` which a listing at `listed_at` reads: all of them without `run_log_days`; with it, those that ended in the last hours, the slice of the store's retention the time of day picks, and those that ended before the server's run log cutoff plus the prune edge.
pub(crate) fn listed_ranges(
    listed_at: DateTime<Utc>,
    since: DateTime<Utc>,
    run_log_days: Option<u16>,
) -> Vec<EndedRange> {
    let Some(run_log_days) = run_log_days else {
        return vec![(since, None)];
    };
    let span: TimeDelta = listed_at - since;
    let slice: i32 = i32::try_from(listed_at.num_seconds_from_midnight() / SLICE_SECONDS)
        .unwrap_or(RECALL_DELIVERY_SLICES - 1);
    let edge: DateTime<Utc> = listed_at - TimeDelta::days(i64::from(run_log_days))
        + TimeDelta::hours(RECALL_DELIVERY_PRUNE_EDGE_HOURS);
    let mut ranges: Vec<EndedRange> = vec![
        (
            since.max(listed_at - TimeDelta::hours(RECALL_DELIVERY_RECENT_HOURS)),
            None,
        ),
        (
            since + span * slice / RECALL_DELIVERY_SLICES,
            Some(since + span * (slice + 1) / RECALL_DELIVERY_SLICES),
        ),
        (since, Some(edge)),
    ];
    ranges.retain(|(start, end)| end.is_none_or(|end| end > *start));
    ranges.sort_by_key(|(start, _)| *start);
    ranges.into_iter().fold(Vec::new(), merged)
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
