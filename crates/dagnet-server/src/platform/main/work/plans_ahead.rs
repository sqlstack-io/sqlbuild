//! Count earlier unclaimed plans for this target on the same read as the waiting plan.
use chrono::{DateTime, Utc};
use dagnet_store::store::{
    errors::ControlError,
    main::query::query,
    models::{ControlTransaction, Parameter},
};
use uuid::Uuid;

pub async fn plans_ahead(
    transaction: ControlTransaction,
    (location_id, target, request_id): (Uuid, &str, Uuid),
    requested_at: DateTime<Utc>,
) -> Result<(ControlTransaction, i64), ControlError> {
    let now = transaction.now;
    let (transaction, rows) = query(
        transaction,
        "SELECT COUNT(*) AS ahead FROM {prefix}location_work w \
         WHERE w.location_id=$1 AND w.target=$2 AND w.completed_at IS NULL AND w.expires_at>$3 \
         AND w.claim_id IS NULL AND w.request_json->'work'->>'kind'='plan' \
         AND (w.requested_at<$4 OR (w.requested_at=$4 AND w.request_id<$5))",
        vec![
            Parameter::Id(location_id),
            Parameter::Text(target.to_owned()),
            Parameter::Time(now),
            Parameter::Time(requested_at),
            Parameter::Id(request_id),
        ],
    )
    .await?;
    let ahead = rows.first().and_then(|row| row["ahead"].as_i64());
    Ok((transaction, ahead.unwrap_or(0)))
}
