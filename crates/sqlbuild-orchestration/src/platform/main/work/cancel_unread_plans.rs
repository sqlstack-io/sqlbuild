//! A plan no one is waiting for is cancelled, to spare the location and the warehouse the work.

use chrono::TimeDelta;
use serde_json::json;
use uuid::Uuid;

use crate::platform::_helpers::plans::plan_errors::finish_plans_with_error;
use crate::platform::constants::{
    PLAN_CANCELLED_CODE, PLAN_LEFT_SECONDS, PLAN_UNREAD_SECONDS, STALLED_WORK_PAGE,
};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// Cancel one page of unfinished plans, of one location target or every one, that no one has read for `PLAN_UNREAD_SECONDS`, counting from the request when never read, or whose requester left their page `PLAN_LEFT_SECONDS` ago without reading them since; how many were cancelled.
pub(crate) async fn cancel_unread_plans(
    transaction: ControlTransaction,
    scope: Option<(Uuid, &str)>,
) -> Result<(ControlTransaction, usize), ControlError> {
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
    let transaction = finish_plans_with_error(
        transaction,
        &plans,
        &json!({"code": PLAN_CANCELLED_CODE, "message": "Cancelled: no one was waiting for this plan"}),
    )
    .await?;
    Ok((transaction, plans.len()))
}

fn identity<T: serde::de::DeserializeOwned>(
    row: &std::collections::BTreeMap<String, serde_json::Value>,
    key: &str,
) -> Result<T, ControlError> {
    serde_json::from_value(row.get(key).cloned().unwrap_or_default())
        .map_err(|error| ControlError::Invalid(format!("invalid work identity: {error}")))
}
