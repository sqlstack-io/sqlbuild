//! `worker_sink_row`: a worker's Recall record as the server stores it.

use dagnet_store::store::errors::ControlError;
use sqlbuild_recall::records::models::{RecallRow, RowEnvelope};

use crate::run_output::models::RecallRecord;
use crate::runs::_helpers::lifecycle::recall::claim_record;

/// `record` under `envelope`, with the IDs the server's own copy gives it, so the live copy and the server's copy hold the same rows.
pub(crate) fn worker_sink_row(
    envelope: &RowEnvelope,
    record: &RecallRecord,
) -> Result<RecallRow, ControlError> {
    claim_record(envelope, record)
}
