//! Run a frozen selection's plan or build with its audits selectable.

use sqlbuild_cli::run_selectors::models::PastRunSource;

use crate::planner_selection::_helpers::past_runs::{with_frozen, with_past_run_source};
use crate::planner_selection::constants::FROZEN_SELECTION_READS_NO_RUNS;

/// Run `run` with its audits selectable, by its selectors or its pinned job's; a frozen selection reads no past runs, since the server resolved its run selectors when it froze it.
pub fn with_frozen_selection<T>(run: impl FnOnce() -> T) -> T {
    let source = PastRunSource::Unavailable(FROZEN_SELECTION_READS_NO_RUNS.to_owned());
    with_past_run_source(Some(source), || with_frozen(run))
}
