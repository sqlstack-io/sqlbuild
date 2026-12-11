//! A location process the server doesn't know for a target is refused work until it checks in; the refusal is audited under the location, so its health can say how long it has lasted.

use std::net::IpAddr;

use chrono::TimeDelta;
use serde_json::json;
use uuid::Uuid;

use crate::platform::_helpers::health::location_refusal::audit_location_refusal;
use crate::platform::constants::{WORK_REFUSAL_REPEAT_SECONDS, WORK_REFUSED};
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit, query::query};
use crate::store::models::{ControlStore, Parameter, TransactionMode};

/// Records that `location_id` was refused work for `target` in request `refused` (its ID and the caller's address), unless a refusal since the target's newest check-in was recorded within the repeat window, so a location retrying every few seconds writes one record per window, or the target is one the location never published or checked in for, so a made-up target name writes nothing.
pub(crate) async fn record_work_refusal(
    store: &ControlStore,
    (location_id, target): (Uuid, &str),
    refused: (Uuid, Option<IpAddr>),
) -> Result<(), ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let repeat = transaction.now - TimeDelta::seconds(WORK_REFUSAL_REPEAT_SECONDS);
    let (transaction, skipped) = query(
        transaction,
        "SELECT 1 AS present WHERE EXISTS (SELECT 1 FROM sqb_security_audit a WHERE a.occurred_at>$1 \
         AND a.action=$2 AND a.scope_json ->> 'location_id'=$3 AND a.scope_json ->> 'target'=$4 \
         AND NOT EXISTS (SELECT 1 FROM sqb_location_instances i WHERE i.location_id=$5 AND i.target=$4 \
         AND i.last_seen_at>=a.occurred_at)) \
         OR (NOT EXISTS (SELECT 1 FROM sqb_current_snapshots c WHERE c.location_id=$5 AND c.target=$4) \
         AND NOT EXISTS (SELECT 1 FROM sqb_location_instances i WHERE i.location_id=$5 AND i.target=$4))",
        vec![
            Parameter::Time(repeat),
            Parameter::Text(WORK_REFUSED.to_owned()),
            Parameter::Text(location_id.to_string()),
            Parameter::Text(target.to_owned()),
            Parameter::Id(location_id),
        ],
    )
    .await?;
    if !skipped.is_empty() {
        return commit(transaction).await;
    }
    audit_location_refusal(
        transaction,
        (location_id, refused),
        (
            WORK_REFUSED,
            json!({"location_id": location_id, "target": target}),
            json!({"allowed": false}),
        ),
    )
    .await
}
