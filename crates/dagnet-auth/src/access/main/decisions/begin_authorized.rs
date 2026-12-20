//! A person operation authorizes inside its own transaction: a read for a read, under one store lock for a write.

use uuid::Uuid;

use crate::access::main::decisions::authorize_person::authorize_person;
use crate::access::models::PermissionScope;
use crate::access::types::{AccessAction, AmbientGrant};
use crate::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::models::{ControlStore, ControlTransaction, TransactionMode};

pub async fn begin_authorized<A: AccessAction>(
    (store, mode): (&ControlStore, TransactionMode),
    credentials: (&AuditContext, Uuid),
    scope: &PermissionScope<A>,
    default_role: impl AmbientGrant<A> + Copy,
) -> Result<(ControlTransaction, AuditContext), ControlError> {
    authorize_person(begin(store, mode).await?, credentials, scope, default_role).await
}
