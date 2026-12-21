//! Read durable work inside a caller's existing transaction, including fenced sensor completion.

use uuid::Uuid;

use crate::platform::types::StoredLocationWork;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

pub(crate) async fn read_location_work(
    transaction: ControlTransaction,
    request_id: Uuid,
) -> Result<(ControlTransaction, Option<StoredLocationWork>), ControlError> {
    dagnet_server::platform::main::work::read_location_work::read_location_work(
        transaction,
        request_id,
    )
    .await
}
