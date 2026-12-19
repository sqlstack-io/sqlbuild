//! The permissions adding a password person needs, read cheaply before hashing and then decided under lock.

use crate::access::main::decisions::authorize_person::authorize_person;
use crate::access::main::decisions::begin_authorized::begin_authorized;
use crate::access::models::{NoAmbientGrant, PermissionScope};
use crate::access::types::AccessAction;
use crate::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ControlStore, ControlTransaction, TransactionMode};
use uuid::Uuid;

/// A write transaction authorized for every one of `scopes`, each refusal audited.
pub async fn authorized<A: AccessAction>(
    store: &ControlStore,
    (context, actor): (&AuditContext, Uuid),
    scopes: &[PermissionScope<A>],
) -> Result<(ControlTransaction, AuditContext), ControlError> {
    let (mut transaction, mut authorized) = begin_authorized(
        (store, TransactionMode::Write),
        (context, actor),
        &scopes[0],
        NoAmbientGrant,
    )
    .await?;
    for scope in &scopes[1..] {
        (transaction, authorized) =
            authorize_person(transaction, (context, actor), scope, NoAmbientGrant).await?;
    }
    Ok((transaction, authorized))
}
