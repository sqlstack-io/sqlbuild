//! Administrators who assign roles see what each role usable on a target grants and how many hold it.

use uuid::Uuid;

use crate::authorization::_helpers::custom_roles::decode_roles_descriptions;
use crate::authorization::models::Action;
use crate::authorization::types::RoleOverview;
use crate::snapshots::main::reads::read_snapshot_documents::read_snapshot_documents;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::ControlTransaction;

/// Built-in roles first, then custom roles by key; requires `role.assign` everywhere.
pub async fn list_role_definitions(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    (location_id, target): (Uuid, &str),
) -> Result<Vec<RoleOverview>, ControlError> {
    dagnet_server::access::main::list_role_definitions::list_role_definitions::<Action>(
        store,
        (context, credentials),
        (location_id, target),
    )
    .await
}

impl dagnet_server::access::types::RoleDescriptions for Action {
    async fn descriptions(
        transaction: ControlTransaction,
        snapshot_id: Uuid,
    ) -> Result<
        (
            ControlTransaction,
            std::collections::BTreeMap<String, String>,
        ),
        ControlError,
    > {
        let (transaction, documents) =
            read_snapshot_documents(transaction, snapshot_id, Some(&["roles"])).await?;
        Ok((
            transaction,
            decode_roles_descriptions(documents.get("roles"))?,
        ))
    }
}
