use crate::platform::constants::HEARTBEAT_PAGE;
use chrono::{DateTime, Utc};
use dagnet_store::store::{
    errors::ControlError,
    main::{query::query, write::write},
    models::{ControlStore, Parameter},
};
/// Deletes one page per writer transaction until a page comes back short, so the lock is never held long.
pub async fn drain(
    store: &ControlStore,
    sql: &str,
    cutoffs: impl Fn(DateTime<Utc>) -> Vec<Parameter>,
) -> Result<(), ControlError> {
    loop {
        let deleted = write(store, |transaction| async {
            let mut parameters = cutoffs(transaction.now);
            parameters.push(Parameter::Integer(HEARTBEAT_PAGE as i64));
            let (transaction, rows) = query(transaction, sql, parameters).await?;
            Ok((transaction, rows.len()))
        })
        .await?;
        if deleted < HEARTBEAT_PAGE {
            return Ok(());
        }
        tokio::task::yield_now().await;
    }
}
