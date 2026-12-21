use crate::platform::main::work::read_location_work::read_location_work;
use crate::platform::models::{StoredLocationWork, WaitingRow};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use uuid::Uuid;
/// The oldest republish of the target that no location has claimed, finished, let expire or stalled on; a request arriving now joins it.
pub async fn waiting_republish<R: serde::de::DeserializeOwned>(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
) -> Result<(ControlTransaction, Option<Uuid>), ControlError> {
    let now = transaction.now;
    let (transaction, rows) = query_records::<WaitingRow>(
        transaction,
        "SELECT request_id FROM {prefix}location_work \
         WHERE location_id=$1 AND target=$2 AND claim_id IS NULL AND completed_at IS NULL AND expires_at>$3 \
         AND request_json->'work'->>'kind'='republish' ORDER BY requested_at, request_id LIMIT 1",
        vec![
            Parameter::Id(location_id),
            Parameter::Text(target.to_owned()),
            Parameter::Time(now),
        ],
    )
    .await?;
    let Some(request_id) = rows.into_iter().next().map(|row| row.request_id) else {
        return Ok((transaction, None));
    };
    let (transaction, stored) =
        read_location_work::<StoredLocationWork<R>>(transaction, request_id).await?;
    let waiting = stored.is_some_and(|stored| stored.stalled == 0);
    Ok((transaction, waiting.then_some(request_id)))
}
