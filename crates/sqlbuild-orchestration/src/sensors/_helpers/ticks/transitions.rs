//! Failure health is derived from decisive executed facts, never a mutable health flag.

use std::collections::BTreeSet;

use crate::run_core::runs::models::NodeOutcome;
use crate::sensors::models::{NodeEventKind, NodeSensorEvent};
use dagnet_server::sensors::models::EventScope;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// The kind of event the node's outcome is for the sensor's `kinds`, if any; a recovery is a success after a failure.
pub(crate) async fn matching_transition(
    transaction: ControlTransaction,
    scope: EventScope<'_>,
    node: &NodeSensorEvent,
    kinds: &BTreeSet<NodeEventKind>,
) -> Result<(ControlTransaction, Option<NodeEventKind>), ControlError> {
    let outcome = node.status;
    if outcome == NodeOutcome::Success && kinds.contains(&NodeEventKind::Success) {
        return Ok((transaction, Some(NodeEventKind::Success)));
    }
    let kind = match outcome {
        NodeOutcome::Success => NodeEventKind::Recovered,
        NodeOutcome::Failed => NodeEventKind::Failed,
        _ => return Ok((transaction, None)),
    };
    if !kinds.contains(&kind) {
        return Ok((transaction, None));
    }
    let (transaction, rows) = query(
        transaction,
        "SELECT n.status FROM sqb_run_nodes n JOIN sqb_runs r ON r.run_id=n.run_id \
         WHERE n.node_key=$1 AND n.finished_storage_id<$2 AND n.status IN ('success','failed') \
         AND n.started_at IS NOT NULL AND r.location_id=$3 AND r.target=$4 AND r.kind<>'group' \
         ORDER BY n.finished_storage_id DESC LIMIT 1",
        vec![
            Parameter::Text(node.node_key.clone()),
            Parameter::Integer(node.finished_storage_id),
            Parameter::Id(scope.location_id),
            Parameter::Text(scope.target.into()),
        ],
    )
    .await?;
    let failed = rows
        .first()
        .is_some_and(|row| row["status"] == NodeOutcome::Failed.as_str());
    Ok((
        transaction,
        ((outcome == NodeOutcome::Success) == failed).then_some(kind),
    ))
}
