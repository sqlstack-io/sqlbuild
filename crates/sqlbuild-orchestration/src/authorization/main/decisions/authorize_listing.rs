//! A location-wide listing needs view coverage of every node in the current snapshot; it is never filtered.

use uuid::Uuid;

use crate::authorization::main::decisions::authorize_listed_nodes::authorize_listed_nodes;
use crate::authorization::models::DefaultRole;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

pub(crate) async fn authorize_listing(
    transaction: ControlTransaction,
    credentials: (&AuditContext, Uuid),
    (location_id, target): (Uuid, &str),
    default_role: DefaultRole,
) -> Result<(ControlTransaction, AuditContext), ControlError> {
    let (transaction, context, _) = authorize_listed_nodes(
        transaction,
        credentials,
        (location_id, target),
        default_role,
    )
    .await?;
    Ok((transaction, context))
}
