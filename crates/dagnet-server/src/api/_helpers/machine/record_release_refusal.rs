//! A location refused for running another host release is audited under the location, so its page can say why it stopped checking in.

use chrono::TimeDelta;
use serde_json::json;
use uuid::Uuid;

use crate::api::_helpers::machine::record_location_refusal::record_location_refusal;
use crate::api::constants::{
    RELEASE_REFUSAL_INTERVAL_SECONDS, RELEASE_REFUSAL_REPEAT_SECONDS, RELEASE_REFUSED,
};
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ControlStore, Parameter};

/// Records that `location_id`, naming release `client` or none, was refused for `reason`, unless the same refusal was recorded within the repeat window, or within the interval and the location hasn't checked in since, so a retrying location can't flood the audit even while another of its processes checks in.
pub(crate) async fn record_release_refusal(
    store: &ControlStore,
    context: &AuditContext,
    (location_id, client, reason): (Uuid, Option<&str>, &str),
) -> Result<(), ControlError> {
    record_location_refusal(
        store,
        (
            "SELECT 1 AS present FROM {prefix}security_audit a WHERE a.occurred_at>$1 AND a.action=$2 \
             AND a.scope_json ->> 'location_id'=$3 AND COALESCE(a.after_json ->> 'client_version','')=$4 \
             AND (a.occurred_at>$6 OR NOT EXISTS (SELECT 1 FROM {prefix}location_instances i WHERE i.location_id=$5 AND i.last_seen_at>=a.occurred_at)) \
             LIMIT 1",
            |now| {
                vec![
                    Parameter::Time(now - TimeDelta::seconds(RELEASE_REFUSAL_INTERVAL_SECONDS)),
                    Parameter::Text(RELEASE_REFUSED.to_owned()),
                    Parameter::Text(location_id.to_string()),
                    Parameter::Text(client.unwrap_or_default().to_owned()),
                    Parameter::Id(location_id),
                    Parameter::Time(now - TimeDelta::seconds(RELEASE_REFUSAL_REPEAT_SECONDS)),
                ]
            },
        ),
        (location_id, (context.request_id, context.ip_address)),
        (
            RELEASE_REFUSED,
            json!({"location_id": location_id}),
            json!({"allowed": false, "client_version": client, "reason": reason}),
        ),
    )
    .await
}
