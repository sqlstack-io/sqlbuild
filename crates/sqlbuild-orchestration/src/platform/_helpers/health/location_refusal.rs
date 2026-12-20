//! A request the server refused a location is audited as that location, so its health can say why.

use std::net::IpAddr;

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use uuid::Uuid;

use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

/// Appends refusal `action` of `location_id` with its `scope` and `after` facts, attributed to the location's token and the refused request (its ID and the caller's address), unless `skip`, a query given its parameters at the transaction's time, returns a row because the refusal needs no new record.
pub(crate) async fn record_location_refusal(
    store: &ControlStore,
    (skip, parameters): (&str, impl FnOnce(DateTime<Utc>) -> Vec<Parameter>),
    (location_id, (request_id, ip_address)): (Uuid, (Uuid, Option<IpAddr>)),
    (action, scope, after): (&str, Value, Value),
) -> Result<(), ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let now = transaction.now;
    let (transaction, skipped) = query(transaction, skip, parameters(now)).await?;
    if !skipped.is_empty() {
        return commit(transaction).await;
    }
    let context = AuditContext {
        actor: format!("location:{location_id}"),
        granting_role: "location-token".into(),
        request_id,
        ip_address,
    };
    let transaction = append_audit(
        transaction,
        &context,
        (Uuid::now_v7(), action),
        (scope, json!(null), after),
    )
    .await?;
    commit(transaction).await
}
