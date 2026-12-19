//! What one location work poll asks the claim query for: the scope it takes and the plans it leaves to the session's other plan slots.

use chrono::{DateTime, TimeDelta, Utc};
use uuid::Uuid;

use crate::platform::_helpers::location::work_stall::stalled_rows;
use crate::platform::constants::{
    HELD_PLAN_LIMIT, PLAN_LEFT_SECONDS, PLAN_UNREAD_SECONDS, STALLED_WORK_PAGE,
};
use crate::platform::models::{LocationWorkPoll, LocationWorkScope};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlTransaction;
use dagnet_store::store::models::Parameter;
use dagnet_store::store::types::Row;

/// The claim query's filter on held plans and its parameters, in placeholder order; a poll holding more plans than a location runs is refused.
pub(crate) fn poll_parameters(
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
pub(crate) async fn needs_writer(
    read: ControlTransaction,
    location_id: Uuid,
    poll: &LocationWorkPoll,
) -> Result<(ControlTransaction, bool), ControlError> {
    let now = read.now;
    let (read, rows) = candidates(read, location_id, poll).await?;
    if !rows.is_empty() {
        return Ok((read, true));
    }
    let (read, live) = query(read, "SELECT request_id FROM sqb_location_work WHERE location_id=$1 AND target=$2 AND completed_at IS NULL AND expires_at>$3 LIMIT 1", vec![Parameter::Id(location_id), Parameter::Text(poll.target.clone()), Parameter::Time(now)]).await?;
    if live.is_empty() {
        return Ok((read, false));
    }
    let scope = Some((location_id, poll.target.as_str()));
    let (read, stalled) = stalled_rows(read, scope).await?;
    if !stalled.is_empty() {
        return Ok((read, true));
    }
    let (read, unread) = unread_plans(read, scope).await?;
    Ok((read, !unread.is_empty()))
}

pub(crate) async fn candidates(
    transaction: ControlTransaction,
    location_id: Uuid,
    poll: &LocationWorkPoll,
) -> Result<(ControlTransaction, Vec<Row>), ControlError> {
    let (held, parameters) = poll_parameters(location_id, poll, transaction.now)?;
    query(transaction,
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
        parameters).await
}

pub(crate) async fn unread_plans(
    transaction: ControlTransaction,
    scope: Option<(Uuid, &str)>,
) -> Result<(ControlTransaction, Vec<(Uuid, Option<Uuid>)>), ControlError> {
    let now = transaction.now;
    let mut parameters: Vec<Parameter> = vec![
        Parameter::Time(now),
        Parameter::Time(now - TimeDelta::seconds(PLAN_UNREAD_SECONDS)),
        Parameter::Time(now - TimeDelta::seconds(PLAN_LEFT_SECONDS)),
    ];
    let scoped: &str = if let Some((location_id, target)) = scope {
        parameters.push(Parameter::Id(location_id));
        parameters.push(Parameter::Text(target.to_owned()));
        " AND w.location_id=$4 AND w.target=$5"
    } else {
        ""
    };
    parameters.push(Parameter::Integer(STALLED_WORK_PAGE));
    let limit: usize = parameters.len();
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT w.request_id, w.session_id FROM sqb_location_work w \
             WHERE w.completed_at IS NULL AND w.expires_at>$1 \
             AND w.request_json->'work'->>'kind'='plan' \
             AND (COALESCE(w.last_polled_at, w.requested_at)<$2 OR w.left_at<$3){scoped} \
             ORDER BY w.requested_at, w.request_id LIMIT ${limit}"
        ),
        parameters,
    )
    .await?;
    let mut plans: Vec<(Uuid, Option<Uuid>)> = Vec::with_capacity(rows.len());
    for row in rows {
        plans.push((identity(&row, "request_id")?, identity(&row, "session_id")?));
    }
    Ok((transaction, plans))
}

fn identity<T: serde::de::DeserializeOwned>(
    row: &std::collections::BTreeMap<String, serde_json::Value>,
    key: &str,
) -> Result<T, ControlError> {
    serde_json::from_value(row.get(key).cloned().unwrap_or_default())
        .map_err(|error| ControlError::Invalid(format!("invalid work identity: {error}")))
}
