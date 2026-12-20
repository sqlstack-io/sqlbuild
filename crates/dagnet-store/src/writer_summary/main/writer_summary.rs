//! Sum up one store's recent writer waits and holds, overall and by operation.

use std::sync::atomic::Ordering;

use crate::store::constants::WRITER_ACTIVITY_WINDOW;
use crate::store::models::{WriterActivity, WriterSample};
use crate::writer_summary::_helpers::operations::operation_summaries;
use crate::writer_summary::_helpers::times::turns_and_times;
use crate::writer_summary::models::{WriterOperationSummary, WriterSummary};

/// `activity`'s waits and holds over the window, overall and by operation, the longest total wait and hold first; `None` when it has none.
pub fn writer_summary(activity: &WriterActivity) -> Option<WriterSummary> {
    let samples: Vec<WriterSample> = activity.recent();
    let (over_budget_today, longest) = activity
        .budget
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .summary(chrono::Utc::now());
    if samples.is_empty() && longest.is_none() && over_budget_today == 0 {
        return None;
    }
    let waiting: u64 = activity.waiting.load(Ordering::Relaxed);
    let operations: Vec<WriterOperationSummary> = operation_summaries(&samples);
    let all: Vec<&WriterSample> = samples.iter().collect();
    let (turns, wait_ms, hold_ms) = turns_and_times(&all);
    Some(WriterSummary {
        over_budget_today,
        longest_hour_ms: longest
            .as_ref()
            .map(|(_, duration, _)| duration.as_millis() as u64),
        longest_hour_ended_at: longest.as_ref().map(|(at, _, _)| *at),
        longest_hour_operation: longest.map(|(_, _, operation)| operation),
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
        operations,
    })
}
