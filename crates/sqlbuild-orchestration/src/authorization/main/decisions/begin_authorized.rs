//! A person operation authorizes inside its own transaction: a read for a read, under one store lock for a write.

use uuid::Uuid;

use crate::authorization::main::decisions::authorize_person::authorize_person;
use crate::credentials::models::{AuditContext, DefaultRole, PermissionScope};
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::models::{ControlStore, ControlTransaction, TransactionMode};

pub(crate) async fn begin_authorized(
    (store, mode): (&ControlStore, TransactionMode),
    credentials: (&AuditContext, Uuid),
    scope: &PermissionScope,
    default_role: DefaultRole,
) -> Result<(ControlTransaction, AuditContext), ControlError> {
    authorize_person(begin(store, mode).await?, credentials, scope, default_role).await
}
