//! A location refused for running another SQLBuild release is audited under the location, so its page can say why it stopped checking in.

use chrono::TimeDelta;
use serde_json::json;
use uuid::Uuid;

use crate::credentials::main::audit::append_audit::append_audit;
use crate::credentials::models::AuditContext;
use crate::platform::constants::{
    RELEASE_REFUSAL_INTERVAL_SECONDS, RELEASE_REFUSAL_REPEAT_SECONDS, RELEASE_REFUSED,
};
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit, query::query};
use crate::store::models::{ControlStore, Parameter, TransactionMode};

/// Records that `location_id`, naming release `client` or none, was refused for `reason`, unless the same refusal was recorded within the repeat window, or within the interval and the location hasn't checked in since, so a retrying location can't flood the audit even while another of its processes checks in.
pub(crate) async fn record_release_refusal(
    store: &ControlStore,
    context: &AuditContext,
    (location_id, client, reason): (Uuid, Option<&str>, &str),
) -> Result<(), ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let since = transaction.now - TimeDelta::seconds(RELEASE_REFUSAL_INTERVAL_SECONDS);
    let repeat = transaction.now - TimeDelta::seconds(RELEASE_REFUSAL_REPEAT_SECONDS);
    let (transaction, recorded) = query(
        transaction,
        "SELECT 1 AS present FROM sqb_security_audit a WHERE a.occurred_at>$1 AND a.action=$2 \
         AND a.scope_json ->> 'location_id'=$3 AND COALESCE(a.after_json ->> 'client_version','')=$4 \
         AND (a.occurred_at>$6 OR NOT EXISTS (SELECT 1 FROM sqb_location_instances i WHERE i.location_id=$5 AND i.last_seen_at>=a.occurred_at)) \
         LIMIT 1",
        vec![
            Parameter::Time(since),
            Parameter::Text(RELEASE_REFUSED.to_owned()),
            Parameter::Text(location_id.to_string()),
            Parameter::Text(client.unwrap_or_default().to_owned()),
            Parameter::Id(location_id),
            Parameter::Time(repeat),
        ],
    )
    .await?;
    if !recorded.is_empty() {
        return commit(transaction).await;
    }
    let context = AuditContext {
        actor: format!("location:{location_id}"),
        granting_role: "location-token".into(),
        ..context.clone()
    };
    let transaction = append_audit(
        transaction,
        &context,
        (Uuid::now_v7(), RELEASE_REFUSED),
        (
            json!({"location_id": location_id}),
            json!(null),
            json!({"allowed": false, "client_version": client, "reason": reason}),
        ),
    )
    .await?;
    commit(transaction).await
}
