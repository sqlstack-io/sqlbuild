//! The exit code of `sqb test`.

use crate::run_output::models::RunCounts;

/// 1 when a test failed or timed out; else 2 when a selected test didn't run where asked; else 0.
#[must_use]
pub fn test_exit_code(counts: &RunCounts) -> i32 {
    if counts.fail + counts.timeout > 0 {
        1
    } else if counts.not_run > 0 {
        2
    } else {
        0
    }
}
