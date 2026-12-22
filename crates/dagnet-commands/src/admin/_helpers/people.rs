//! Commands that change a person by ID and say whom they changed.

use dagnet_auth::access::main::administrators::grant_admin::grant_admin;
use dagnet_auth::credentials::main::sessions::set_password::set_password;
use dagnet_auth::credentials::models::{AuditContext, PasswordAuthority};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use uuid::Uuid;

use crate::admin::main::name_or_id::name_or_id;
use crate::admin::models::AdminDone;

pub(crate) async fn provide_password<R>(
    store: &ControlStore,
    context: &AuditContext,
    (id, password): (Uuid, String),
) -> Result<AdminDone<R>, ControlError> {
    let name: String = name_or_id(store, id).await?;
    let authority = PasswordAuthority::Operator(id);
    set_password(store, context, authority, &password).await?;
    Ok(AdminDone::PasswordSet { id, name })
}

pub(crate) async fn restore_admin<R>(
    store: &ControlStore,
    context: &AuditContext,
    id: Uuid,
) -> Result<AdminDone<R>, ControlError> {
    let name: String = name_or_id(store, id).await?;
    grant_admin(store, context, id).await?;
    Ok(AdminDone::AdminGranted { id, name })
}
