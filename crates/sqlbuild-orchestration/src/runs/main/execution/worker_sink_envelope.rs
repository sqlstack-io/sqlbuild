//! `worker_sink_envelope`: the envelope a worker's live Recall copy writes its own invocation under.

use chrono::{DateTime, Utc};
use sqlbuild_recall::records::models::RowEnvelope;
use uuid::Uuid;

use crate::runs::_helpers::lifecycle::output::{claim_row_envelope, worker_invocation_envelope};

/// The envelope the server stores the worker's invocation `local` under for claim `claim_id`, claimed at `claimed_at` in the snapshot's `sqb_version`.
pub(crate) fn worker_sink_envelope(
    claim_id: Uuid,
    (claimed_at, sqb_version): (DateTime<Utc>, String),
    local: &str,
) -> RowEnvelope {
    worker_invocation_envelope(
        claim_row_envelope(claim_id, (claimed_at, sqb_version)),
        local,
    )
}
