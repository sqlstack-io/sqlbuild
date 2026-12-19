//! Serialized leases fence results from replaced location instances and uncertain poll retries; plans and previews go last, a poll takes only the work its scope names and never a plan it names as held, and a plan or republish never moves to another instance.

use uuid::Uuid;

use crate::platform::_helpers::location::work_lease::claim_lease;
use crate::platform::_helpers::location::work_poll::poll_parameters;
use crate::platform::main::installation::require_instance::require_instance;
use crate::platform::main::work::fail_stalled_work::fail_stalled_work;
use crate::platform::main::work::read_location_work::read_location_work;
use crate::platform::models::{LocationWorkClaim, LocationWorkPoll};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

pub async fn claim_location_work(
    store: &ControlStore,
    location_id: Uuid,
    poll: &LocationWorkPoll,
) -> Result<Option<LocationWorkClaim>, ControlError> {
    let transaction = require_instance(
        begin(store, TransactionMode::Write).await?,
        (location_id, poll.session_id, &poll.target),
    )
    .await?;
    let (transaction, _) =
        fail_stalled_work(transaction, Some((location_id, &poll.target))).await?;
    let now = transaction.now;
    let (held, parameters) = poll_parameters(location_id, poll, now)?;
    let (transaction, rows) = query(transaction,
        &format!("SELECT w.request_id FROM sqb_location_work w WHERE w.location_id=$1 AND w.target=$2 \
         AND w.expires_at>$3 AND w.completed_at IS NULL{held} \
         AND (w.claimed_until IS NULL OR w.claimed_until<=$3 OR w.session_id=$4) \
         AND (w.claim_id IS NULL OR w.session_id=$4 OR w.request_json->'work'->>'kind' NOT IN ('plan','republish')) \
         AND (($5 IN ('all','work') AND w.request_json->'work'->>'kind' IN ('check_connection','sync_warehouse')) \
         OR ($5 IN ('all','plans') AND w.request_json->'work'->>'kind' IN ('plan','preview')) \
         OR ($5<>'plans' AND w.request_json->'work'->>'kind'='republish') OR ($5 IN ('all','work') AND EXISTS ( \
         SELECT 1 FROM sqb_sensor_evaluation_events e JOIN sqb_triggers t ON t.trigger_id=e.trigger_id \
         JOIN sqb_trigger_state s ON s.trigger_id=t.trigger_id JOIN sqb_scheduler_lease l ON l.name='scheduler' \
         WHERE e.evaluation_id=w.request_id AND e.phase='requested' AND s.status='running' \
         AND t.snapshot_id=w.snapshot_id AND t.removed_in_snapshot_id IS NULL AND l.expires_at>$3 \
         AND l.epoch=CAST(e.fact_json->'request'->>'epoch' AS BIGINT) \
         AND NOT EXISTS (SELECT 1 FROM sqb_sensor_evaluation_events f \
         WHERE f.evaluation_id=e.evaluation_id AND f.phase<>'requested')))) \
         ORDER BY CASE WHEN w.request_json->'work'->>'kind' IN ('plan','preview') THEN 1 ELSE 0 END, w.requested_at, w.request_id LIMIT 1"),
        parameters).await?;
    let Some(row) = rows.first() else {
        commit(transaction).await?;
        return Ok(None);
    };
    let request_id = serde_json::from_value(row["request_id"].clone())
        .map_err(|error| ControlError::Invalid(format!("invalid work identity: {error}")))?;
    let (transaction, stored) = read_location_work(transaction, request_id).await?;
    let stored = stored.ok_or_else(|| ControlError::Invalid("location work disappeared".into()))?;
    let (claim_id, lease_expires_at) = claim_lease(&stored, poll.session_id, now)?;
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_location_work SET claim_id=$1, session_id=$2, claimed_until=$3, \
         last_progress_at=CASE WHEN claim_id=$1 THEN last_progress_at END, \
         progress_step=CASE WHEN claim_id=$1 THEN progress_step END WHERE request_id=$4",
        vec![
            Parameter::Id(claim_id),
            Parameter::Id(poll.session_id),
            Parameter::Time(lease_expires_at),
            Parameter::Id(request_id),
        ],
    )
    .await?;
    commit(transaction).await?;
    Ok(Some(LocationWorkClaim {
        request: stored.record.request_json,
        generation: stored.record.generation,
        claim_id,
        session_id: poll.session_id,
        lease_expires_at,
    }))
}
