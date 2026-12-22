//! What one location work poll asks the claim query for: the scope it takes and the plans it leaves to the session's other plan slots.

use crate::platform::constants::HELD_PLAN_LIMIT;
use crate::platform::models::{LocationWorkPoll, LocationWorkScope};
use chrono::{DateTime, Utc};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlTransaction;
use dagnet_store::store::models::Parameter;
use dagnet_store::store::types::Row;
use uuid::Uuid;

/// The claim query's filter on held plans and its parameters, in placeholder order; a poll holding more plans than a location runs is refused.
fn poll_parameters(
    location_id: Uuid,
    poll: &LocationWorkPoll,
    now: DateTime<Utc>,
) -> Result<(String, Vec<Parameter>), ControlError> {
    if poll.held.len() > HELD_PLAN_LIMIT {
        return Err(ControlError::Invalid(format!(
            "a poll may hold at most {HELD_PLAN_LIMIT} plans"
        )));
    }
    let scope: &str = match poll.scope {
        LocationWorkScope::All => "all",
        LocationWorkScope::Work => "work",
        LocationWorkScope::Plans => "plans",
        LocationWorkScope::RepublishOnly => "republish_only",
    };
    let held: String = if poll.held.is_empty() {
        String::new()
    } else {
        format!(
            " AND w.request_id NOT IN ({})",
            Parameter::placeholders(6..=5 + poll.held.len())
        )
    };
    let mut parameters: Vec<Parameter> = vec![
        Parameter::Id(location_id),
        Parameter::Text(poll.target.clone()),
        Parameter::Time(now),
        Parameter::Id(poll.session_id),
        Parameter::Text(scope.to_owned()),
    ];
    parameters.extend(poll.held.iter().copied().map(Parameter::Id));
    Ok((held, parameters))
}
pub(crate) async fn candidates(
    kinds: &[&str],
    transaction: ControlTransaction,
    location_id: Uuid,
    poll: &LocationWorkPoll,
) -> Result<(ControlTransaction, Vec<Row>), ControlError> {
    let (held, mut parameters) = poll_parameters(location_id, poll, transaction.now)?;
    let placeholders = if kinds.is_empty() {
        "NULL".to_owned()
    } else {
        Parameter::placeholders(parameters.len() + 1..=parameters.len() + kinds.len())
    };
    parameters.extend(kinds.iter().map(|kind| Parameter::Text((*kind).to_owned())));
    query(transaction,
        &format!("SELECT w.request_id FROM {{prefix}}location_work w WHERE w.location_id=$1 AND w.target=$2 \
         AND w.expires_at>$3 AND w.completed_at IS NULL{held} \
         AND (w.claimed_until IS NULL OR w.claimed_until<=$3 OR w.session_id=$4) \
         AND (w.claim_id IS NULL OR w.session_id=$4 OR w.request_json->'work'->>'kind' NOT IN ('plan','republish')) \
         AND (($5 IN ('all','work') AND w.request_json->'work'->>'kind' IN ({placeholders})) \
         OR ($5 IN ('all','plans') AND w.request_json->'work'->>'kind' IN ('plan','preview')) \
         OR ($5<>'plans' AND w.request_json->'work'->>'kind'='republish') OR ($5 IN ('all','work') AND EXISTS ( \
         SELECT 1 FROM {{prefix}}sensor_evaluation_events e JOIN {{prefix}}triggers t ON t.trigger_id=e.trigger_id \
         JOIN {{prefix}}trigger_state s ON s.trigger_id=t.trigger_id JOIN {{prefix}}scheduler_lease l ON l.name='scheduler' \
         WHERE e.evaluation_id=w.request_id AND e.phase='requested' AND s.status='running' \
         AND t.snapshot_id=w.snapshot_id AND t.removed_in_snapshot_id IS NULL AND l.expires_at>$3 \
         AND l.epoch=CAST(e.fact_json->'request'->>'epoch' AS BIGINT) \
         AND NOT EXISTS (SELECT 1 FROM {{prefix}}sensor_evaluation_events f \
         WHERE f.evaluation_id=e.evaluation_id AND f.phase<>'requested')))) \
         ORDER BY CASE WHEN w.request_json->'work'->>'kind' IN ('plan','preview') THEN 1 ELSE 0 END, w.requested_at, w.request_id LIMIT 1"),
        parameters).await
}
