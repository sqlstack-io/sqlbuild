use crate::runs::_helpers::nodes::node_list;
use crate::runs::constants::NODE_WAITS_CLEARED_EVENT;
use crate::runs::models::NodeWait;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;
/// Hand released nodes to their earliest waiters. A terminal release (`None`) also frees every slot and clears worker ownership.
pub async fn release_nodes(
    mut transaction: ControlTransaction,
    append_run_events: impl AsyncFnOnce(
        ControlTransaction,
        Vec<((Uuid, Uuid), &'static str, serde_json::Value)>,
    ) -> Result<(ControlTransaction, Vec<i64>), ControlError>,
    run_id: Uuid,
    nodes: Option<&BTreeSet<String>>,
) -> Result<ControlTransaction, ControlError> {
    let mut parameters = vec![Parameter::Id(run_id)];
    let filter = if let Some(nodes) = nodes {
        parameters.push(Parameter::Json(json!(nodes)));
        format!(" AND node_key IN ({})", node_list(&transaction))
    } else {
        String::new()
    };
    (transaction, _) = query(
        transaction,
        &format!("DELETE FROM {{prefix}}write_claim_waits WHERE run_id=$1{filter}"),
        parameters.clone(),
    )
    .await?;
    let released;
    (transaction, released) = query(
        transaction,
        &format!(
            "DELETE FROM {{prefix}}write_claims WHERE run_id=$1{filter} RETURNING target, node_key"
        ),
        parameters,
    )
    .await?;
    let (transaction, cleared) = hand_over(transaction, run_id, &released).await?;
    let mut events = Vec::with_capacity(cleared.len());
    for (run_id, waits) in cleared {
        let mut nodes: Vec<&str> = waits.iter().map(|wait| wait.node_key.as_str()).collect();
        nodes.sort_unstable();
        let event_id = Uuid::new_v5(
            &run_id,
            format!("{NODE_WAITS_CLEARED_EVENT}\n{}", nodes.join("\n")).as_bytes(),
        );
        events.push((
            (run_id, event_id),
            NODE_WAITS_CLEARED_EVENT,
            json!({"waits": waits}),
        ));
    }
    let (mut transaction, _) = append_run_events(transaction, events).await?;
    if nodes.is_none() {
        for statement in [
            "DELETE FROM {prefix}concurrency_slots WHERE run_id=$1",
            "UPDATE {prefix}runs SET worker_instance=NULL, container_id=NULL, claimed_at=NULL, \
             last_heartbeat_at=NULL WHERE run_id=$1",
        ] {
            (transaction, _) = query(transaction, statement, vec![Parameter::Id(run_id)]).await?;
        }
    }
    Ok(transaction)
}

/// Give each released node to the run that has waited for it longest, and record on each such run what it got from `from`.
async fn hand_over(
    mut transaction: ControlTransaction,
    from: Uuid,
    released: &[Row],
) -> Result<(ControlTransaction, BTreeMap<Uuid, Vec<NodeWait>>), ControlError> {
    let mut cleared: BTreeMap<Uuid, Vec<NodeWait>> = BTreeMap::new();
    let mut by_target: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for row in released {
        if let (Some(target), Some(node)) = (
            row.get("target").and_then(serde_json::Value::as_str),
            row.get("node_key").and_then(serde_json::Value::as_str),
        ) {
            by_target.entry(target).or_default().push(node);
        }
    }
    for (target, nodes) in by_target {
        let places = node_list(&transaction);
        let parameters = vec![
            Parameter::Text(target.into()),
            Parameter::Json(json!(nodes)),
        ];
        let grant = format!(
            "INSERT INTO {{prefix}}write_claims (target, node_key, run_id) \
             SELECT w.target, w.node_key, w.run_id FROM {{prefix}}write_claim_waits w \
             WHERE w.target=$1 AND w.node_key IN ({places}) AND NOT EXISTS (\
             SELECT 1 FROM {{prefix}}write_claim_waits v WHERE v.target=w.target \
             AND v.node_key=w.node_key AND v.claimed_storage_id<w.claimed_storage_id)"
        );
        let shares = "CASE WHEN (SELECT location_id FROM {prefix}runs r WHERE r.run_id={prefix}write_claims.run_id)=\
                      (SELECT location_id FROM {prefix}runs WHERE run_id=$3) THEN 1 ELSE 0 END AS shares_location";
        let sql = if transaction.is_postgres() {
            format!(
                "WITH granted AS ({grant} RETURNING target, node_key, run_id, {shares}), \
                     cleared AS (DELETE FROM {{prefix}}write_claim_waits w USING granted g WHERE \
                     w.target=g.target AND w.node_key=g.node_key AND w.run_id=g.run_id) \
                     SELECT node_key, run_id, shares_location FROM granted"
            )
        } else {
            format!("{grant} RETURNING node_key, run_id, {shares}")
        };
        let mut lookup = parameters.clone();
        lookup.push(Parameter::Id(from));
        let next;
        (transaction, next) = query(transaction, &sql, lookup).await?;
        if next.is_empty() {
            continue;
        }
        cleared = record_grants(cleared, from, next)?;
        if transaction.is_postgres() {
            continue;
        }
        (transaction, _) = query(
            transaction,
            &format!(
                "DELETE FROM {{prefix}}write_claim_waits WHERE target=$1 AND node_key IN ({places}) \
                     AND EXISTS (SELECT 1 FROM {{prefix}}write_claims c \
                     WHERE c.target={{prefix}}write_claim_waits.target \
                     AND c.node_key={{prefix}}write_claim_waits.node_key \
                     AND c.run_id={{prefix}}write_claim_waits.run_id)"
            ),
            parameters,
        )
        .await?;
    }
    Ok((transaction, cleared))
}

fn record_grants(
    mut cleared: BTreeMap<Uuid, Vec<NodeWait>>,
    from: Uuid,
    next: Vec<Row>,
) -> Result<BTreeMap<Uuid, Vec<NodeWait>>, ControlError> {
    for row in next {
        let (Some(node), Some(run_id)) = (
            row.get("node_key").and_then(serde_json::Value::as_str),
            row.get("run_id").and_then(serde_json::Value::as_str),
        ) else {
            continue;
        };
        let run_id =
            Uuid::parse_str(run_id).map_err(|error| ControlError::Invalid(error.to_string()))?;
        let shares_location = row
            .get("shares_location")
            .and_then(serde_json::Value::as_i64)
            == Some(1);
        cleared.entry(run_id).or_default().push(NodeWait {
            node_key: node.to_owned(),
            run_id: shares_location.then_some(from),
            job_key: None,
        });
    }
    Ok(cleared)
}
