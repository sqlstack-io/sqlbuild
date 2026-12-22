//! A location-wide listing needs view coverage of every node in the current snapshot; it is never filtered.

use uuid::Uuid;

use crate::access::main::authorize_listed_nodes::authorize_listed_nodes;
use crate::api::models::DefaultRole;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

pub async fn authorize_listing<A: dagnet_auth::access::types::AccessAction + Send + Sync>(
    transaction: ControlTransaction,
    credentials: (&AuditContext, Uuid),
    (location_id, target): (Uuid, &str),
    default_role: DefaultRole,
) -> Result<(ControlTransaction, AuditContext), ControlError>
where
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    let (transaction, context, _) = authorize_listed_nodes::<A>(
        transaction,
        credentials,
        (location_id, target),
        default_role,
    )
    .await?;
    Ok((transaction, context))
}
