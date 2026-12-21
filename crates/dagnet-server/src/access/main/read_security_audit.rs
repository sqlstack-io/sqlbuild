//! Live installation-wide audit permission and each bounded page share one transaction.

use uuid::Uuid;

use crate::access::types::AuditAccess;
use dagnet_auth::access::main::administrators::principal_names::principal_names;
use dagnet_auth::access::main::decisions::begin_authorized::begin_authorized;
use dagnet_auth::access::models::NoAmbientGrant;
use dagnet_auth::access::models::PermissionScope;
use dagnet_auth::credentials::main::audit::read_audit_events::read_audit_events;
use dagnet_auth::credentials::models::{AuditContext, SecurityAuditEvent};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::TransactionMode;

pub async fn read_security_audit<A: AuditAccess>(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    (cursor, limit): ((i64, Option<i64>), u32),
) -> Result<Vec<SecurityAuditEvent>, ControlError> {
    let (transaction, _) = begin_authorized(
        (store, TransactionMode::Read),
        (context, credentials),
        &PermissionScope::action(A::audit_view(), None),
        NoAmbientGrant,
    )
    .await?;
    let (transaction, mut events) = read_audit_events(transaction, (cursor, limit)).await?;
    let (transaction, names) = principal_names(transaction).await?;
    commit(transaction).await?;
    for event in &mut events {
        if let Some((name, kind)) = names.get(&event.actor) {
            event.actor_name = Some(name.clone());
            event.actor_kind = Some(*kind);
        }
    }
    Ok(events)
}
