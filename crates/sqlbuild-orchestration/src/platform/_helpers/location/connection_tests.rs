//! Connection-test submission and reads share live action authority under the store lock.

use uuid::Uuid;

use crate::authorization::models::Action;
use crate::platform::_helpers::location::location_actions::authorize_location_action;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// No credentials means a trusted direct-store owner, never an HTTP-supplied role.
pub(crate) async fn authorize_connection_test(
    transaction: ControlTransaction,
    (context, credentials): (&AuditContext, Option<Uuid>),
    (location_id, target): (Uuid, &str),
) -> Result<(ControlTransaction, AuditContext), ControlError> {
    authorize_location_action(
        transaction,
        (context, credentials),
        (Action::ConnectionTest, location_id, target),
    )
    .await
}
