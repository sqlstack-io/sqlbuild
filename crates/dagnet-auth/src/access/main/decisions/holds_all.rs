//! The permissions adding a password person needs, read cheaply before hashing and then decided under lock.

use crate::access::main::decisions::decide_grant::decide_grant;
use crate::access::main::decisions::person_role_rows::person_role_rows;
use crate::access::models::{GrantDecision, NoAmbientGrant, PermissionScope};
use crate::access::types::AccessAction;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};
use uuid::Uuid;

/// Whether `actor` holds every one of `scopes`, read without recording anything, so a refused request never pays for hashing.
pub async fn holds_all<A: AccessAction>(
    store: &ControlStore,
    actor: Uuid,
    scopes: &[PermissionScope<A>],
) -> Result<bool, ControlError> {
    let (transaction, rows) =
        person_role_rows(begin(store, TransactionMode::Read).await?, actor, None).await?;
    commit(transaction).await?;
    Ok(rows.is_some_and(|rows| {
        scopes.iter().all(|scope| {
            matches!(
                decide_grant(&rows, scope, NoAmbientGrant),
                GrantDecision::Granted(_)
            )
        })
    }))
}
