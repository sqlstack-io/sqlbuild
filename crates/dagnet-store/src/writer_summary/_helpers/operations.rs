//! A store's writer samples summed up by operation.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::store::models::WriterSample;
use crate::writer_summary::_helpers::times::{total_time, turns_and_times};
use crate::writer_summary::models::WriterOperationSummary;

/// `samples` by operation, the longest total wait and hold first.
pub(crate) fn operation_summaries(samples: &[WriterSample]) -> Vec<WriterOperationSummary> {
    let mut by_operation: BTreeMap<&str, Vec<&WriterSample>> = BTreeMap::new();
    for sample in samples {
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
    operations
        .into_iter()
        .map(|(_, operation)| operation)
        .collect()
}
