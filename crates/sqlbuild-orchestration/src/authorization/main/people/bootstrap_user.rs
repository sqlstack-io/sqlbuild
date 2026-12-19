//! Direct local store ownership creates the first person as administrator; later people use grant-admin.

use serde_json::json;
use uuid::Uuid;

use dagnet_auth::access::main::administrators::grant_installation_admin::grant_installation_admin;
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::main::identities::insert_principal::insert_principal;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, TransactionMode};

pub async fn bootstrap_user(
    store: &ControlStore,
    context: &AuditContext,
    name: &str,
) -> Result<Uuid, ControlError> {
    let (transaction, rows) = query(
        begin(store, TransactionMode::Write).await?,
        "SELECT principal_id FROM sqb_principals LIMIT 1",
        vec![],
    )
    .await?;
    if !rows.is_empty() {
        return Err(ControlError::Invalid(
            "people already exist, so bootstrap is closed; use grant-admin".into(),
        ));
    }
    let (transaction, principal_id) =
        insert_principal(transaction, context, (Uuid::now_v7(), name)).await?;
    let (transaction, _) =
        grant_installation_admin(transaction, context, principal_id, "bootstrap").await?;
    commit(
        append_audit(
            transaction,
            context,
            (
                Uuid::new_v5(&principal_id, b"administrator-initialized"),
                "admin.initialized",
            ),
            (
                json!({"installation":true}),
                json!(null),
                json!({"principal_id":principal_id}),
            ),
        )
        .await?,
    )
    .await?;
    Ok(principal_id)
}
