//! The target's current jobs and groups, inside the caller's transaction, for other domains' reads.

use uuid::Uuid;

use crate::declarations::_helpers::reads::jobs_in;
use crate::declarations::models::JobRecord;
use dagnet_server::declarations::models::ServerPoolCaps;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Each current job and group of `target`, its pools against this server's `caps`.
pub(crate) async fn current_jobs(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    caps: &ServerPoolCaps,
) -> Result<(ControlTransaction, Vec<JobRecord>), ControlError> {
    jobs_in(
        transaction,
        (location_id, target),
        &caps.on((location_id, target)),
    )
    .await
}
