//! `upstream_outcomes`: how every node of `request`'s upstream members ended, in the attempts it was decided from, which the member's build decides its own nodes from as one build would; empty for a run outside a group.

use crate::run_core::group_outcomes::models::UpstreamOutcome;
use crate::run_core::runs::_helpers::groups::selection::group_upstream_outcomes;
use crate::run_core::runs::main::groups::load_group::load_group;
use crate::run_core::runs::types::{RunHost, RunRequestFields};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// How every node of `request`'s upstream members ended, in the attempts it was decided from, which the member's build decides its own nodes from as one build would; empty for a run outside a group. Each node is read from the latest attempt of its upstream job, by its place among the job's retries rather than when it ended, that recorded it and had ended when this run was claimed, as a retry or resume reruns only part of a job, so a retry that starts later changes nothing here; only upstream jobs with a member in this group run count, and one with no such attempt is refused rather than read in part, as a member is claimed only once every member it runs after has ended, unless its `start_by` deadline passed, when it reads what those members have committed.
pub(crate) async fn upstream_outcomes<H: RunHost>(
    transaction: ControlTransaction,
    request: &H::Request,
) -> Result<(ControlTransaction, Vec<UpstreamOutcome>), ControlError> {
    let (Some(parent_id), Some(_)) = (request.parent_run_id(), request.job_key()) else {
        return Ok((transaction, Vec::new()));
    };
    let (transaction, group) = load_group::<H>(transaction, parent_id).await?;
    let (transaction, mut outcomes) =
        group_upstream_outcomes(transaction, &group, &[request]).await?;
    Ok((
        transaction,
        outcomes.remove(&request.run_id()).unwrap_or_default(),
    ))
}
