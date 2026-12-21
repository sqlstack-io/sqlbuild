use crate::access::main::authorize_listing::authorize_listing;
use crate::api::models::DefaultRole;
use crate::evidence::_helpers::scope::run_recall_scope;
use crate::evidence::types::RunRecallRead;
use dagnet_auth::access::main::decisions::authorize_person::authorize_person;
use dagnet_auth::access::models::PermissionScope;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::TransactionMode;
use uuid::Uuid;
/// Listing view first so unknown runs look refused, then the run, then any sensitive action on its selection.
pub async fn begin_run_recall<A>(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    (location_id, target, run_id): (Uuid, &str, Uuid),
    (default_role, sensitive): (DefaultRole, Option<A>),
) -> Result<Option<RunRecallRead<A>>, ControlError>
where
    A: dagnet_auth::access::types::AccessAction + Send + Sync,
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    let (transaction, context) = authorize_listing::<A>(
        begin(store, TransactionMode::Read).await?,
        (context, credentials),
        (location_id, target),
        default_role,
    )
    .await?;
    let (transaction, scope) = run_recall_scope(transaction, (location_id, target, run_id)).await?;
    let Some(scope) = scope else {
        commit(transaction).await?;
        return Ok(None);
    };
    let Some(action) = sensitive else {
        return Ok(Some((transaction, scope, None)));
    };
    let permission = PermissionScope {
        action,
        location_id: Some(location_id),
        target: Some(target.into()),
        nodes: scope.selection.clone(),
    };
    let (transaction, context) = authorize_person(
        transaction,
        (&context, credentials),
        &permission,
        default_role,
    )
    .await?;
    Ok(Some((transaction, scope, Some((context, permission)))))
}
