use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

use crate::sensors::_helpers::attempts::{ATTEMPT, decoded_attempt};
use crate::sensors::types::{LastAttempt, Sensor};
use uuid::Uuid;
/// The newest requested evaluation and its terminal phase (`None` while it is in flight); `Some(Err(detail))` when it was recorded by an earlier release in a form that no longer decodes. Facts are append-only, so a caller treats that as no previous attempt rather than failing until the next one.
pub async fn last_attempt<D: Sensor>(
    transaction: ControlTransaction,
    trigger_id: Uuid,
) -> Result<(ControlTransaction, Option<LastAttempt<D>>), ControlError> {
    let (transaction, rows) = query(transaction, ATTEMPT, vec![Parameter::Id(trigger_id)]).await?;
    let last: Option<LastAttempt<D>> = rows.first().map(decoded_attempt);
    Ok((transaction, last))
}
