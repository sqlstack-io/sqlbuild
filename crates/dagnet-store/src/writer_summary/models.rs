//! A store's recent writer waits and holds, overall and by operation.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// One server's control database writes over the last minute: how many writers wait for a turn, and how long writers waited for their turn and held the writer lock, overall and by operation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct WriterSummary {
    /// This server's over-budget writes since midnight UTC or server start, whichever came later.
    #[serde(default)]
    pub over_budget_today: u64,
    /// Longest completed hold in the past hour, in milliseconds.
    pub longest_hour_ms: Option<u64>,
    pub longest_hour_operation: Option<String>,
    pub longest_hour_ended_at: Option<DateTime<Utc>>,
    /// How far back the summary looks, in seconds.
    pub window_seconds: u64,
    /// Writers waiting for a turn now.
    pub waiting: u64,
    /// The most writers waiting at once.
    pub peak_waiting: u64,
    /// Turns writers asked for.
    pub turns: u64,
    /// How long writers waited for their turn, in milliseconds.
    pub wait_ms: WriterTimes,
    /// How long writers held the writer lock, in milliseconds.
    pub hold_ms: WriterTimes,
    /// The same by operation, the longest total wait and hold first.
    pub operations: Vec<WriterOperationSummary>,
}

/// One operation's control database writes over the last minute.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct WriterOperationSummary {
    /// The API route the writes served, or `background work`.
    pub operation: String,
    pub turns: u64,
    pub wait_ms: WriterTimes,
    pub hold_ms: WriterTimes,
}

/// The median, 95th percentile and longest of some writer times, in whole milliseconds; all zero when there were none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct WriterTimes {
    pub p50: u64,
    pub p95: u64,
    pub max: u64,
}
