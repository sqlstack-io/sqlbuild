//! Table rows for the `sqb dev` foreground session.

use sqlbuild_orchestration::declarations::models::TriggerRecord;
use sqlbuild_orchestration::runs::models::{RunListing, RunRecord};
use sqlbuild_orchestration::store::errors::ControlError;

use crate::dev_session::types::SeenRuns;

/// A `sqb debug --json` report and the adapter and warehouse state read from it.
pub(super) struct OutcomeTestCase {
    pub(super) description: &'static str,
    pub(super) report: String,
    pub(super) expected_adapter: &'static str,
    pub(super) expected_state: String,
}

/// A stderr chunk from `sqb debug` and how it splits into client text and SQLBuild rows.
pub(super) struct SplitTestCase {
    pub(super) description: &'static str,
    pub(super) chunk: &'static str,
    pub(super) expected_client: &'static str,
    pub(super) expected_rows: Vec<&'static str>,
}

/// Polls of the run feed, each listing its runs or failing, and the lines each poll prints.
pub(super) struct RunFeedTestCase {
    pub(super) description: &'static str,
    pub(super) polls: Vec<Result<RunListing, ControlError>>,
    pub(super) expected_lines: Vec<Vec<String>>,
}

/// One run poll: what was seen before, the runs read newest first, and the event lines it yields.
pub(super) struct RunPollTestCase {
    pub(super) description: &'static str,
    pub(super) seen: Option<SeenRuns>,
    pub(super) runs: Vec<RunRecord>,
    pub(super) expected_messages: Vec<String>,
}

/// Reads of the triggers after each publication, each listing them or failing, and the lines each read prints.
pub(super) struct TriggerFeedTestCase {
    pub(super) description: &'static str,
    pub(super) reads: Vec<Result<Vec<TriggerRecord>, ControlError>>,
    pub(super) expected_lines: Vec<Vec<String>>,
}
