//! Targets whose work requests the server has refused since their last check-in, for longer than the grace period and still.

use chrono::TimeDelta;

use crate::api::constants::{
    WORK_REFUSAL_GRACE_SECONDS, WORK_REFUSAL_WINDOW_SECONDS, WORK_REFUSED,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;

/// Each unarchived target whose oldest refusal since its newest check-in is older than the grace period and whose newest is within it.
pub async fn refused_targets(
    transaction: ControlTransaction,
) -> Result<(ControlTransaction, Vec<Row>), ControlError> {
    let now = transaction.now;
    query(
        transaction,
        "SELECT a.scope_json ->> 'location_id' AS location_id, a.scope_json ->> 'target' AS target \
         FROM {prefix}security_audit a JOIN {prefix}locations l ON CAST(l.location_id AS TEXT)=a.scope_json ->> 'location_id' \
         WHERE a.action=$1 AND a.occurred_at>$2 AND l.archived_at IS NULL \
         AND NOT EXISTS (SELECT 1 FROM {prefix}location_instances i WHERE i.location_id=l.location_id \
         AND i.target=a.scope_json ->> 'target' AND i.last_seen_at>=a.occurred_at) \
         GROUP BY a.scope_json ->> 'location_id', a.scope_json ->> 'target' \
         HAVING MIN(a.occurred_at)<=$3 AND MAX(a.occurred_at)>$3",
        vec![
            Parameter::Text(WORK_REFUSED.to_owned()),
            Parameter::Time(now - TimeDelta::seconds(WORK_REFUSAL_WINDOW_SECONDS)),
            Parameter::Time(now - TimeDelta::seconds(WORK_REFUSAL_GRACE_SECONDS)),
        ],
    )
    .await
}
