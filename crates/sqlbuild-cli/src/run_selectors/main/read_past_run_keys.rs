//! Read the past runs a command's selectors name, from the server it names or the local Recall history.

use std::collections::BTreeSet;

use crate::run_selectors::_helpers::past_runs::past_runs;
use crate::run_selectors::models::{PastRunKeys, PastRunSource};
use crate::run_selectors::types::PastRunKeysById;

/// What each run `ids` names selected, didn't finish and skipped, or why one can't be read.
pub fn read_past_run_keys(
    source: &PastRunSource,
    ids: &BTreeSet<String>,
) -> Result<PastRunKeysById, String> {
    past_runs(
        source,
        ids,
        |_, run| {
            Ok(PastRunKeys {
                selected: run.selected,
                failed: run.failed,
                skipped: run.skipped,
            })
        },
        |_, _, results| {
            Ok(PastRunKeys {
                selected: results.selected,
                failed: results.failed,
                skipped: results.skipped,
            })
        },
    )
}
