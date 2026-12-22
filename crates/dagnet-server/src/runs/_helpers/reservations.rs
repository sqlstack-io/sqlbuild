use crate::runs::_helpers::nodes::node_list;
use crate::runs::models::NodeWait;
use crate::runs::types::AdmissionRequest;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use serde_json::json;
use std::collections::BTreeSet;
/// Take free nodes and wait, in `claimed` order, for held ones; each wait names its holder when it shares the run's location.
pub(crate) async fn reserve_nodes<R: AdmissionRequest>(
    mut transaction: ControlTransaction,
    request: &R,
    claimed: i64,
) -> Result<(ControlTransaction, Vec<NodeWait>), ControlError> {
    let request = request.admission();
    let mut waits: Vec<NodeWait> = Vec::new();
    let nodes: Vec<_> = request.write_set.iter().map(|node| json!(node)).collect();
    let places = node_list(&transaction);
    for chunk in ControlTransaction::json_chunks(nodes) {
        let taken;
        (transaction, taken) = query(
            transaction,
            &format!(
                "INSERT INTO {{prefix}}write_claims (target, node_key, run_id) \
                 SELECT $1, n.node_key, $3 FROM ({places}) n WHERE true \
                 ON CONFLICT (target, node_key) DO NOTHING RETURNING node_key"
            ),
            vec![
                Parameter::Text(request.target.to_owned()),
                Parameter::Json(json!(chunk)),
                Parameter::Id(request.run_id),
            ],
        )
        .await?;
        let taken: BTreeSet<&str> = taken
            .iter()
            .filter_map(|row| row.get("node_key").and_then(serde_json::Value::as_str))
            .collect();
        let held: Vec<_> = chunk
            .into_iter()
            .filter(|node| !taken.contains(node.as_str().unwrap_or_default()))
            .collect();
        if held.is_empty() {
            continue;
        }
        let order = transaction.byte_order("c.node_key");
        let holders;
        (transaction, holders) = query(
            transaction,
            &format!(
                "SELECT c.node_key, CASE WHEN r.location_id=$3 THEN c.run_id END AS run_id \
                 FROM {{prefix}}write_claims c JOIN {{prefix}}runs r ON r.run_id=c.run_id \
                 WHERE c.target=$1 AND c.node_key IN ({places}) ORDER BY {order}"
            ),
            vec![
                Parameter::Text(request.target.to_owned()),
                Parameter::Json(json!(held)),
                Parameter::Id(request.location_id),
            ],
        )
        .await?;
        waits.extend(
            holders
                .into_iter()
                .map(decode_row)
                .collect::<Result<Vec<NodeWait>, _>>()?,
        );
        (transaction, _) = query(
            transaction,
            &format!(
                "INSERT INTO {{prefix}}write_claim_waits (target, node_key, run_id, claimed_storage_id) \
                 SELECT $1, n.node_key, $3, $4 FROM ({places}) n"
            ),
            vec![
                Parameter::Text(request.target.to_owned()),
                Parameter::Json(serde_json::Value::Array(held)),
                Parameter::Id(request.run_id),
                Parameter::Integer(claimed),
            ],
        )
        .await?;
    }
    Ok((transaction, waits))
}
