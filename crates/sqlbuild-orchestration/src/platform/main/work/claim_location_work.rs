//! Serialized leases fence results from replaced location instances and uncertain poll retries; plans go last, and a plan or republish never moves to another instance.

use chrono::Duration;
use uuid::Uuid;

use crate::platform::_helpers::location::work_stall::fail_stalled_work;
use crate::platform::constants::{PLAN_LEASE_SECONDS, REPUBLISH_LEASE_SECONDS, WORK_LEASE_SECONDS};
use crate::platform::main::installation::require_instance::require_instance;
use crate::platform::main::work::read_location_work::read_location_work;
use crate::platform::models::{LocationWork, LocationWorkClaim, LocationWorkPoll};
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::main::query::query;
use crate::store::models::{ControlStore, Parameter, TransactionMode};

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
    let (transaction, rows) = query(transaction,
        "SELECT w.request_id FROM sqb_location_work w WHERE w.location_id=$1 AND w.target=$2 \
         AND w.expires_at>$3 AND w.completed_at IS NULL \
         AND (w.claimed_until IS NULL OR w.claimed_until<=$3 OR w.session_id=$4) \
         AND (w.claim_id IS NULL OR w.session_id=$4 OR w.request_json->'work'->>'kind' NOT IN ('plan','republish')) \
         AND (($5<>'republish_only' AND w.request_json->'work'->>'kind' IN ('check_connection','sync_warehouse','plan')) \
         OR w.request_json->'work'->>'kind'='republish' OR ($5<>'republish_only' AND EXISTS ( \
         SELECT 1 FROM sqb_sensor_evaluation_events e JOIN sqb_triggers t ON t.trigger_id=e.trigger_id \
         JOIN sqb_trigger_state s ON s.trigger_id=t.trigger_id JOIN sqb_scheduler_lease l ON l.name='scheduler' \
         WHERE e.evaluation_id=w.request_id AND e.phase='requested' AND s.status='running' \
         AND t.snapshot_id=w.snapshot_id AND t.removed_in_snapshot_id IS NULL AND l.expires_at>$3 \
         AND l.epoch=CAST(e.fact_json->'request'->>'epoch' AS BIGINT) \
         AND NOT EXISTS (SELECT 1 FROM sqb_sensor_evaluation_events f \
         WHERE f.evaluation_id=e.evaluation_id AND f.phase<>'requested')))) \
         ORDER BY CASE WHEN w.request_json->'work'->>'kind'='plan' THEN 1 ELSE 0 END, w.requested_at, w.request_id LIMIT 1",
        vec![Parameter::Id(location_id), Parameter::Text(poll.target.clone()), Parameter::Time(now), Parameter::Id(poll.session_id),
            Parameter::Text(poll.scope.as_str().to_owned())]).await?;
    let Some(row) = rows.first() else {
        commit(transaction).await?;
        return Ok(None);
    };
    let request_id = serde_json::from_value(row["request_id"].clone())
        .map_err(|error| ControlError::Invalid(format!("invalid work identity: {error}")))?;
    let (transaction, stored) = read_location_work(transaction, request_id).await?;
    let stored = stored.ok_or_else(|| ControlError::Invalid("location work disappeared".into()))?;
    let lease = match &stored.record.request_json.work {
        LocationWork::Plan { .. } => PLAN_LEASE_SECONDS,
        LocationWork::Republish { .. } => REPUBLISH_LEASE_SECONDS,
        LocationWork::EvaluateSensor { evaluation } => {
            (2 * i64::from(evaluation.definition.timeout_seconds.get())).max(WORK_LEASE_SECONDS)
        }
        _ => WORK_LEASE_SECONDS,
    };
    let retained = stored.session_id == Some(poll.session_id)
        && stored.claimed_until.is_some_and(|until| until > now);
    let (claim_id, lease_expires_at) = if retained {
        (
            stored.claim_id.ok_or(ControlError::Fenced)?,
            stored.claimed_until.ok_or(ControlError::Fenced)?,
        )
    } else {
        (
            Uuid::now_v7(),
            (now + Duration::seconds(lease)).min(stored.record.expires_at),
        )
    };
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
