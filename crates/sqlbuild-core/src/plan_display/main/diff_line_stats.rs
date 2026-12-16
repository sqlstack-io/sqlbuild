//! A unified diff's added and removed line counts, for a plan that carries counts in place of lines.

use crate::plan_display::_helpers::diff_lines::diff_stats;
use crate::plan_display::models::DiffStats;

/// The diff's changed lines; whitespace-only when they match with all whitespace out.
pub fn diff_line_stats(diff: &[String]) -> DiffStats {
    diff_stats(diff)
}
