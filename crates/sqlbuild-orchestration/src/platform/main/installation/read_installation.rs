//! Administrators read when the control store was created and which schema it holds: one digest of its components' checksums.

use uuid::Uuid;

use crate::authorization::models::Action;
use crate::authorization::types::PermissionScope;
use crate::platform::_helpers::maintenance::watchdog::store_bytes;
use crate::platform::models::{
    InstallationRecord, StorageKind, StoredInstallation, StoredSchemaComponent,
};
use dagnet_auth::access::main::decisions::begin_authorized::begin_authorized;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_core::digest::main::sha256_hex::sha256_hex;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::TransactionMode;
use dagnet_store::store::models::{ControlStore, ControlTransaction};

/// Requires `user.manage` everywhere, as the people list does.
pub async fn read_installation(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
) -> Result<InstallationRecord, ControlError> {
    let (transaction, _) = begin_authorized(
        (store, TransactionMode::Read),
        credentials,
        &PermissionScope::action(Action::UserManage, None),
        DefaultRole::None,
    )
    .await?;
    let (transaction, rows): (ControlTransaction, Vec<StoredInstallation>) = query_records(
        transaction,
        "SELECT created_at AS installed_at FROM sqb_installation WHERE singleton=1",
        Vec::new(),
    )
    .await?;
    let (transaction, components): (ControlTransaction, Vec<StoredSchemaComponent>) =
        query_records(
            transaction,
            "SELECT component, checksum, applied_at FROM sqb_schema_components ORDER BY component",
            Vec::new(),
        )
        .await?;
    let (transaction, store_bytes) = store_bytes(transaction).await?;
    commit(transaction).await?;
    let stored = rows.into_iter().next().ok_or_else(|| {
        ControlError::Invalid("the control store has no installation record".into())
    })?;
    let schema_checksum: String = sha256_hex(
        components
            .iter()
            .map(|row| format!("{} {}\n", row.component, row.checksum))
            .collect::<String>()
            .as_bytes(),
    );
    let schema_applied_at = components
        .iter()
        .map(|row| row.applied_at)
        .max()
        .unwrap_or(stored.installed_at);
    let storage: StorageKind = match store {
        ControlStore::Sqlite(_) => StorageKind::Sqlite,
        ControlStore::Postgres(_) => StorageKind::Postgresql,
    };
    Ok(InstallationRecord {
        storage,
        installed_at: stored.installed_at,
        schema_checksum,
        schema_applied_at,
        store_bytes,
    })
}
