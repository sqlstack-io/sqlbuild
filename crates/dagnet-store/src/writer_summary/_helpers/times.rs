//! The turns and times of a store's writer samples.

use std::time::Duration;

use crate::store::models::WriterSample;
use crate::writer_summary::models::WriterTimes;

/// The turns `samples` asked for, and their wait and hold times.
pub(crate) fn turns_and_times(samples: &[&WriterSample]) -> (u64, WriterTimes, WriterTimes) {
    let (waits, holds): (Vec<&&WriterSample>, Vec<&&WriterSample>) =
        samples.iter().partition(|sample| sample.queued.is_some());
    let durations =
        |samples: Vec<&&WriterSample>| samples.iter().map(|sample| sample.took).collect();
    (
        waits.len() as u64,
        writer_times(durations(waits)),
        writer_times(durations(holds)),
    )
}

/// The nearest-rank median, 95th percentile and maximum of `durations`, in whole milliseconds.
fn writer_times(mut durations: Vec<Duration>) -> WriterTimes {
    durations.sort_unstable();
    let rank = |percent: usize| -> u64 {
        let index: usize = (durations.len() * percent).div_ceil(100).saturating_sub(1);
        durations
            .get(index)
            .map_or(0, |duration| duration.as_millis() as u64)
    };
    WriterTimes {
        p50: rank(50),
        p95: rank(95),
        max: rank(100),
    }
}

/// The time `samples` spent waiting for and holding the writer lock, together.
pub(crate) fn total_time(samples: &[&WriterSample]) -> Duration {
    samples.iter().map(|sample| sample.took).sum()
}
