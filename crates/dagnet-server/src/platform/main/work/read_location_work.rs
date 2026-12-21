//! Read durable work inside a caller's existing transaction, including fenced sensor completion.

use uuid::Uuid;

use crate::platform::_helpers::work_stall::{stall_parameters, stall_window, stalled_work_sql};
use crate::platform::constants::STORED_WORK_SELECT;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub async fn read_location_work<T: serde::de::DeserializeOwned>(
    transaction: ControlTransaction,
    request_id: Uuid,
) -> Result<(ControlTransaction, Option<T>), ControlError> {
    let (transaction, window) = stall_window(transaction).await?;
    let mut parameters: Vec<Parameter> = vec![Parameter::Id(request_id)];
    parameters.extend(stall_parameters(&window));
    let (transaction, records) = query_records(
        transaction,
        &format!(
            "{STORED_WORK_SELECT}, CASE WHEN {} THEN 1 ELSE 0 END AS stalled \
             FROM {{prefix}}location_work w WHERE w.request_id=$1",
            stalled_work_sql(2, &window)
        ),
        parameters,
    )
    .await?;
    Ok((transaction, records.into_iter().next()))
}
