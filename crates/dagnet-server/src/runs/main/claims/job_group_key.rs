use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use uuid::Uuid;
/// The job key of the group run `request` is a member of, if its parent is one.
pub async fn job_group_key(
    transaction: ControlTransaction,
    parent: Option<Uuid>,
) -> Result<(ControlTransaction, Option<String>), ControlError> {
    let Some(parent) = parent else {
        return Ok((transaction, None));
    };
    let (transaction, rows) = query(
        transaction,
        "SELECT job_key FROM {prefix}runs WHERE run_id=$1 AND kind='group'",
        vec![Parameter::Id(parent)],
    )
    .await?;
    let key: Option<String> = rows
        .first()
        .and_then(|row| row.get("job_key"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    Ok((transaction, key))
}
