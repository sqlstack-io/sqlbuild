//! Read which of some runs have recorded their end.

use crate::runs::constants::FINISHED_PHASE;
use crate::state_tables::main::text_literals::text_literals;

/// The IDs among `run_ids`, which must be non-empty, that have a `finished` row in the runs table.
pub fn finished_runs_sql(qualified_name: &str, run_ids: &[&str]) -> String {
    format!(
        "SELECT DISTINCT run_id FROM {qualified_name} WHERE phase = '{FINISHED_PHASE}' AND run_id IN ({ids})",
        ids = text_literals(run_ids),
    )
}
