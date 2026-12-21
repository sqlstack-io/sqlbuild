//! One bounded page for the host to finish with its own failure result.
use crate::platform::_helpers::work_stall::{stall_parameters, stall_window, stalled_work_sql};
use crate::platform::constants::{STALLED_WORK_PAGE, STORED_WORK_SELECT};
use dagnet_store::store::{
    errors::ControlError,
    main::query_records::query_records,
    models::{ControlTransaction, Parameter},
};
use uuid::Uuid;
pub async fn stalled_rows<T: serde::de::DeserializeOwned>(
    transaction: ControlTransaction,
    scope: Option<(Uuid, &str)>,
) -> Result<(ControlTransaction, Vec<T>), ControlError> {
    let (transaction, window) = stall_window(transaction).await?;
    let mut parameters: Vec<Parameter> = stall_parameters(&window);
    let scoped: &str = if let Some((location_id, target)) = scope {
        parameters.push(Parameter::Id(location_id));
        parameters.push(Parameter::Text(target.to_owned()));
        " AND w.location_id=$5 AND w.target=$6"
    } else {
        ""
    };
    parameters.push(Parameter::Integer(STALLED_WORK_PAGE));
    let limit: usize = parameters.len();
    query_records::<T>(
        transaction,
        &format!(
            "{STORED_WORK_SELECT}, w.request_id, 1 AS stalled FROM {{prefix}}location_work w \
             WHERE {}{scoped} ORDER BY w.expires_at, w.request_id LIMIT ${limit}",
            stalled_work_sql(1, &window)
        ),
        parameters,
    )
    .await
}
