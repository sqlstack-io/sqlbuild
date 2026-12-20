//! The server log lines of a contended writer summary.

use crate::writer_summary::constants::{CONTENDED_WRITER_WAIT, WRITER_SUMMARY_LOGGED_OPERATIONS};
use crate::writer_summary::models::{WriterSummary, WriterTimes};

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
