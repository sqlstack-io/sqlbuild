//! Return one page of silent targets, excluding archived locations and those with a live successor.
use crate::health::constants::LOCATION_SILENCE_SECONDS;
use crate::platform::models::WatchdogLocation;
use chrono::TimeDelta;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use uuid::Uuid;

pub async fn silent_targets(
    transaction: ControlTransaction,
    after: Option<(Uuid, String)>,
) -> Result<(ControlTransaction, Vec<WatchdogLocation>), ControlError> {
    let mut parameters = vec![Parameter::Time(
        transaction.now - TimeDelta::seconds(LOCATION_SILENCE_SECONDS),
    )];
    let cursor = if let Some((location_id, target)) = after {
        parameters.extend([Parameter::Id(location_id), Parameter::Text(target)]);
        "AND (i.location_id>$2 OR (i.location_id=$2 AND i.target>$3))"
    } else {
        ""
    };
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT i.location_id, i.target, MAX(i.last_seen_at) AS last_seen_at \
         FROM {{prefix}}location_instances i JOIN {{prefix}}locations l ON l.location_id=i.location_id \
         WHERE l.archived_at IS NULL {cursor} GROUP BY i.location_id,i.target \
         HAVING MAX(i.last_seen_at)<$1 ORDER BY i.location_id,i.target LIMIT 100"
        ),
        parameters,
    )
    .await?;
    let locations: Vec<WatchdogLocation> =
        rows.into_iter().map(decode_row).collect::<Result<_, _>>()?;
    Ok((transaction, locations))
}
