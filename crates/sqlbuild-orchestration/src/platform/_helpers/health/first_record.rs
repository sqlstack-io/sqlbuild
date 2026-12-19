//! A health read of one row: the first row of a query inside the caller's transaction, if any, as one typed record.

use serde::de::DeserializeOwned;

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// The first row of `sql` as one typed record, or `None` when it returns no row.
pub(crate) async fn query_first_record<T: DeserializeOwned>(
    transaction: ControlTransaction,
    sql: &str,
    parameters: Vec<Parameter>,
) -> Result<(ControlTransaction, Option<T>), ControlError> {
    let (transaction, records) = query_records(transaction, sql, parameters).await?;
    Ok((transaction, records.into_iter().next()))
}
