use crate::events::_helpers::event_history::{event_scopes, scoped};
use crate::events::models::{UnreadablePlatformEvent, UnreadableRow};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
use uuid::Uuid;
pub async fn scope_skipped_event(
    transaction: ControlTransaction,
    row: UnreadableRow,
) -> Result<(ControlTransaction, UnreadablePlatformEvent), ControlError> {
    let ids: Vec<Uuid> = row.scope.into_iter().collect();
    let (transaction, scopes) = event_scopes(transaction, &ids, &ids).await?;
    Ok((transaction, scoped(row, &scopes)))
}
