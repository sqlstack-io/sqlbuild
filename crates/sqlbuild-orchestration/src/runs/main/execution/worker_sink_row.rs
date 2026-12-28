//! `worker_sink_row`: a worker's Recall record as the server stores it.

use dagnet_store::store::errors::ControlError;
use sqlbuild_recall::records::models::{RecallRow, RowEnvelope};

use crate::run_output::models::RecallRecord;
use crate::runs::_helpers::lifecycle::recall::claim_record;
use crate::runs::models::RunCommand;

/// `record` of a run of `command` under `envelope`, with the IDs and command the server's own copy gives it, so the live copy and the server's copy hold the same rows.
pub(crate) fn worker_sink_row(
    claimed: (&RowEnvelope, RunCommand),
    record: &RecallRecord,
) -> Result<RecallRow, ControlError> {
    claim_record(claimed, record)
}
