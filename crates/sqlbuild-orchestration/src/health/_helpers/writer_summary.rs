//! Sum up one store's recent writer waits and holds for health details and the server log, and log a single long writer hold.

use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::health::constants::{CONTENDED_WRITER_WAIT, WRITER_SUMMARY_LOGGED_OPERATIONS};
use crate::health::models::{WriterOperationSummary, WriterSummary, WriterTimes};
use dagnet_store::store::constants::WRITER_ACTIVITY_WINDOW;
use dagnet_store::store::models::{WriterActivity, WriterSample};

/// `activity`'s waits and holds over the window, overall and by operation, the longest total wait and hold first; `None` when it has none.
pub(crate) fn writer_summary(activity: &WriterActivity) -> Option<WriterSummary> {
    let samples: Vec<WriterSample> = activity.recent();
    if samples.is_empty() {
        return None;
    }
    let waiting: u64 = activity.waiting.load(Ordering::Relaxed);
    let mut by_operation: BTreeMap<&str, Vec<&WriterSample>> = BTreeMap::new();
    for sample in &samples {
        by_operation
            .entry(sample.operation.as_str())
            .or_default()
            .push(sample);
    }
    let mut operations: Vec<(Duration, WriterOperationSummary)> = by_operation
        .into_iter()
        .map(|(operation, samples)| {
            let (turns, wait_ms, hold_ms) = turns_and_times(&samples);
            let total: Duration = total_time(&samples);
            (
                total,
                WriterOperationSummary {
                    operation: operation.to_owned(),
                    turns,
                    wait_ms,
                    hold_ms,
                },
            )
        })
        .collect();
    operations.sort_by(|(left, _), (right, _)| right.cmp(left));
    let all: Vec<&WriterSample> = samples.iter().collect();
    let (turns, wait_ms, hold_ms) = turns_and_times(&all);
    Some(WriterSummary {
        window_seconds: WRITER_ACTIVITY_WINDOW.as_secs(),
        waiting,
        peak_waiting: samples
            .iter()
            .filter_map(|sample| sample.queued)
            .max()
            .unwrap_or_default()
            .max(waiting),
        turns,
        wait_ms,
        hold_ms,
        operations: operations
            .into_iter()
            .map(|(_, operation)| operation)
            .collect(),
    })
}

/// The server log lines for `summary` when some writer waited `CONTENDED_WRITER_WAIT` or longer for its turn: one overall `writer_summary` line, then a `writer_summary_operation` line for each of the operations that waited and held longest; none otherwise.
pub(crate) fn contended_lines(summary: &WriterSummary) -> Vec<String> {
    if u128::from(summary.wait_ms.max) < CONTENDED_WRITER_WAIT.as_millis() {
        return Vec::new();
    }
    let times = |name: &str, times: &WriterTimes| {
        format!(
            "{name}_p50_ms={} {name}_p95_ms={} {name}_max_ms={}",
            times.p50, times.p95, times.max
        )
    };
    let mut lines: Vec<String> = vec![format!(
        "writer_summary window_s={} waiting={} peak_waiting={} turns={} {} {}",
        summary.window_seconds,
        summary.waiting,
        summary.peak_waiting,
        summary.turns,
        times("wait", &summary.wait_ms),
        times("hold", &summary.hold_ms),
    )];
    lines.extend(
        summary
            .operations
            .iter()
            .take(WRITER_SUMMARY_LOGGED_OPERATIONS)
            .map(|operation| {
                format!(
                    "writer_summary_operation operation=\"{}\" turns={} {} {}",
                    operation.operation,
                    operation.turns,
                    times("wait", &operation.wait_ms),
                    times("hold", &operation.hold_ms),
                )
            }),
    );
    lines
}

/// The turns `samples` asked for, and their wait and hold times.
fn turns_and_times(samples: &[&WriterSample]) -> (u64, WriterTimes, WriterTimes) {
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
fn total_time(samples: &[&WriterSample]) -> Duration {
    samples.iter().map(|sample| sample.took).sum()
}

/// One `key=value` log line for a writer hold of `held` by `operation`: an API route template, or `background work`.
pub(crate) fn log_long_writer_hold(operation: &str, held: Duration) {
    eprintln!(
        "long_writer_hold operation={operation} held_ms={}",
        held.as_millis()
    );
}
