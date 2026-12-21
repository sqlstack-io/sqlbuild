use crate::platform::constants::{PLAN_LEFT_SECONDS, PLAN_UNREAD_SECONDS, STALLED_WORK_PAGE};
use chrono::TimeDelta;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlTransaction;
use dagnet_store::store::models::Parameter;
use uuid::Uuid;
pub async fn unread_plans(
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
            "SELECT w.request_id, w.session_id FROM {{prefix}}location_work w \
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
