//! Creating a person never implicitly assigns a role.

use uuid::Uuid;

use crate::credentials::main::identities::insert_principal::insert_principal;
use crate::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::write::write;
use dagnet_store::store::models::ControlStore;

pub async fn create_principal(
    store: &ControlStore,
    context: &AuditContext,
    name: &str,
) -> Result<Uuid, ControlError> {
    write(store, |transaction| {
        insert_principal(transaction, context, (Uuid::now_v7(), name))
    })
    .await
}
