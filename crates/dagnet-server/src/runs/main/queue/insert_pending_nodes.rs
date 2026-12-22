use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use serde_json::Value;
pub async fn insert_pending_nodes(
    transaction: ControlTransaction,
    rows: Vec<Value>,
) -> Result<ControlTransaction, ControlError> {
    let source = if transaction.is_postgres() {
        "jsonb_to_recordset(CAST($1 AS JSONB)) AS j(run_id UUID, node_key TEXT, writes BOOLEAN, materialization TEXT)"
    } else {
        "(SELECT json_extract(value, '$.run_id') AS run_id, json_extract(value, '$.node_key') AS node_key, json_extract(value, '$.writes') AS writes, \
         json_extract(value, '$.materialization') AS materialization FROM json_each($1)) AS j"
    };
    let (transaction, _) = query(
        transaction,
        &format!(
            "INSERT INTO {{prefix}}run_nodes (run_id, node_key, status, writes, materialization) \
             SELECT j.run_id, j.node_key, 'pending', j.writes, j.materialization FROM {source}"
        ),
        vec![Parameter::Json(Value::Array(rows))],
    )
    .await?;
    Ok(transaction)
}
