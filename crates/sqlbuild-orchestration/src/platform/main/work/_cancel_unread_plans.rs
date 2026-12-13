//! A plan no one is waiting for is cancelled, to spare the location and the warehouse the work.

use uuid::Uuid;

use crate::platform::_helpers::location::unread_plans::unread_plans_filter;
use crate::platform::constants::STALLED_WORK_PAGE;
use crate::platform::main::work::cancel_plans::cancel_plans;
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// Cancel one page of unfinished plans, of one location target or every one, that no one has read for `PLAN_UNREAD_SECONDS`, counting from the request when never read, or whose requester left their page `PLAN_LEFT_SECONDS` ago without reading them since; how many were cancelled.
pub(in crate::platform) async fn cancel_unread_plans(
    transaction: ControlTransaction,
    scope: Option<(Uuid, &str)>,
) -> Result<(ControlTransaction, usize), ControlError> {
    let (filter, mut parameters) = unread_plans_filter(transaction.now, scope);
    parameters.push(Parameter::Integer(STALLED_WORK_PAGE));
    let limit: usize = parameters.len();
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT w.request_id, w.session_id FROM sqb_location_work w WHERE {filter} \
             ORDER BY w.requested_at, w.request_id LIMIT ${limit}"
        ),
        parameters,
    )
    .await?;
    let mut plans: Vec<(Uuid, Option<Uuid>)> = Vec::with_capacity(rows.len());
    for row in rows {
        plans.push((identity(&row, "request_id")?, identity(&row, "session_id")?));
    }
    let transaction = cancel_plans(
        transaction,
        &plans,
        "Cancelled: no one was waiting for this plan",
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
