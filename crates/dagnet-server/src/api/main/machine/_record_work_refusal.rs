//! A location process the server doesn't know for a target is refused work until it checks in; the refusal is audited under the location, so its health can say how long it has lasted.

use std::net::IpAddr;

use chrono::TimeDelta;
use serde_json::json;
use uuid::Uuid;

use crate::api::_helpers::machine::record_location_refusal::record_location_refusal;
use crate::api::constants::{WORK_REFUSAL_REPEAT_SECONDS, WORK_REFUSED};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ControlStore, Parameter};

/// Records that `location_id` was refused work for `target` in request `refused` (its ID and the caller's address), unless a refusal since the target's newest check-in was recorded within the repeat window, so a location retrying every few seconds writes one record per window, or the target is one the location never published or checked in for, so a made-up target name writes nothing.
pub(in crate::api) async fn record_work_refusal(
    store: &ControlStore,
    (location_id, target): (Uuid, &str),
    refused: (Uuid, Option<IpAddr>),
) -> Result<(), ControlError> {
    record_location_refusal(
        store,
        (
            "SELECT 1 AS present WHERE EXISTS (SELECT 1 FROM {prefix}security_audit a WHERE a.occurred_at>$1 \
             AND a.action=$2 AND a.scope_json ->> 'location_id'=$3 AND a.scope_json ->> 'target'=$4 \
             AND NOT EXISTS (SELECT 1 FROM {prefix}location_instances i WHERE i.location_id=$5 AND i.target=$4 \
             AND i.last_seen_at>=a.occurred_at)) \
             OR (NOT EXISTS (SELECT 1 FROM {prefix}current_snapshots c WHERE c.location_id=$5 AND c.target=$4) \
             AND NOT EXISTS (SELECT 1 FROM {prefix}location_instances i WHERE i.location_id=$5 AND i.target=$4))",
            |now| {
                vec![
                    Parameter::Time(now - TimeDelta::seconds(WORK_REFUSAL_REPEAT_SECONDS)),
                    Parameter::Text(WORK_REFUSED.to_owned()),
                    Parameter::Text(location_id.to_string()),
                    Parameter::Text(target.to_owned()),
                    Parameter::Id(location_id),
                ]
            },
        ),
        (location_id, refused),
        (
            WORK_REFUSED,
            json!({"location_id": location_id, "target": target}),
            json!({"allowed": false}),
        ),
    )
    .await
}
