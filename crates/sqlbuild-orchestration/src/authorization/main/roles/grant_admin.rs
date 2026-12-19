//! Local store ownership makes an existing person an administrator.

use serde_json::json;
use uuid::Uuid;

use dagnet_auth::access::main::administrators::grant_installation_admin::grant_installation_admin;
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::main::sessions::revoke_session::revoke_session;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_auth::credentials::models::CredentialChange;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

pub async fn grant_admin(
    store: &ControlStore,
    context: &AuditContext,
    principal_id: Uuid,
) -> Result<(), ControlError> {
    let (transaction, people) = query(
        begin(store, TransactionMode::Write).await?,
        "SELECT disabled_at FROM sqb_principals WHERE principal_id=$1",
        vec![Parameter::Id(principal_id)],
    )
    .await?;
    let Some(person) = people.first() else {
        return Err(ControlError::Invalid(
            "grant-admin requires an existing person".into(),
        ));
    };
    let enabled = person["disabled_at"].is_null();
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_principals SET disabled_at=NULL WHERE principal_id=$1",
        vec![Parameter::Id(principal_id)],
    )
    .await?;
    let (transaction, _) =
        grant_installation_admin(transaction, context, principal_id, "local").await?;
    let (mut transaction, sessions_revoked) =
        revoke_session(transaction, context, (principal_id, None)).await?;
    transaction = append_audit(
        transaction,
        context,
        (Uuid::now_v7(), "admin.granted"),
        (
            json!({"principal_id":principal_id}),
            json!({"enabled":enabled}),
            json!({"enabled":true,"role":"admin","sessions_revoked":sessions_revoked}),
        ),
    )
    .await?;
    transaction.changes.insert(CredentialChange::Credentials);
    commit(transaction).await
}
