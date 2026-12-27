//! A target's custom role descriptions come from its published `roles` document.

use uuid::Uuid;

use crate::authorization::models::Action;
use dagnet_server::access::main::decode_role_descriptions::decode_role_descriptions;
use dagnet_server::snapshots::main::read_snapshot_documents::read_snapshot_documents;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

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
            decode_role_descriptions::<Action>(documents.get("roles"))?,
        ))
    }
}
