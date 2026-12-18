//! A person sees a target's ticks only with view on every current node, like each trigger's.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::authorization::main::decisions::authorize_listing::authorize_listing;
use crate::authorization::models::DefaultRole;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_control::scheduler::main::target_ticks_in::target_ticks_in;
use dagnet_control::scheduler::models::TickRecord;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// The target's ticks since `since`, newest first, at most `limit` per trigger (capped at 1000).
pub async fn list_person_target_ticks(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    ((location_id, target), (since, limit)): ((Uuid, &str), (DateTime<Utc>, u32)),
    default_role: DefaultRole,
) -> Result<Vec<TickRecord>, ControlError> {
    let (transaction, _) = authorize_listing(
        begin(store, TransactionMode::Read).await?,
        (context, credentials),
        (location_id, target),
        default_role,
    )
    .await?;
    let (transaction, ticks) =
        target_ticks_in(transaction, (location_id, target), (since, limit)).await?;
    commit(transaction).await?;
    Ok(ticks)
}
