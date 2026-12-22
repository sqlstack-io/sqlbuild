use crate::api::models::DefaultRole;
use crate::evidence::main::begin_run_recall::begin_run_recall;
use crate::evidence::models::RunRecallScope;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::ControlTransaction;
use uuid::Uuid;
/// A run read under listing view, and `action` when given, in the transaction that found the run.
pub async fn run_read<T, A>(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (run, default_role, action): ((Uuid, &str, Uuid), DefaultRole, Option<A>),
    read: impl AsyncFnOnce(
        ControlTransaction,
        &RunRecallScope,
    ) -> Result<(ControlTransaction, T), ControlError>,
) -> Result<Option<T>, ControlError>
where
    A: dagnet_auth::access::types::AccessAction + Send + Sync,
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    let Some((transaction, scope, _)) =
        begin_run_recall(store, credentials, run, (default_role, action)).await?
    else {
        return Ok(None);
    };
    let (transaction, result) = read(transaction, &scope).await?;
    commit(transaction).await?;
    Ok(Some(result))
}
