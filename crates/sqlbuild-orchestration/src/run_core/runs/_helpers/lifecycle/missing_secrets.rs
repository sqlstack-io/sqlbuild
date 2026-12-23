//! The nodes a run couldn't run for a missing secret say so in its node list, so a page needs no read per failed node.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::run_core::runs::constants::{
    MISSING_SECRET_ERROR_CODE, MISSING_SECRET_PHRASE, MISSING_SECRET_PREFIX,
};
use crate::run_core::runs::main::lifecycle::finished_failure::finished_failure;
use crate::run_core::runs::types::{ListedNodeFields, ListedRunNodesFields, RunChangeKind};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Each run's nodes with the worker's message on each that failed unstarted for a missing secret, in one statement for all the runs; any other error text stays behind view.evidence, and an unreadable fact leaves its node without one. The runs' invocations bound the event join, as PostgreSQL has no index on an event's `storage_id`.
pub(crate) async fn with_missing_secrets<C: RunChangeKind, N: ListedRunNodesFields>(
    transaction: ControlTransaction,
    mut runs: Vec<N>,
) -> Result<(ControlTransaction, Vec<N>), ControlError> {
    let possible: Vec<Uuid> = runs
        .iter()
        .filter(|run| run.nodes().iter().any(failed_unstarted_for_a_secret))
        .map(|run| run.run_id())
        .collect();
    if possible.is_empty() {
        return Ok((transaction, runs));
    }
    let count = possible.len();
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT n.run_id, n.node_key, e.invocation_id, e.payload FROM {{prefix}}run_nodes n \
             JOIN recall_events e ON e.storage_id=n.finished_storage_id \
             WHERE n.run_id IN ({}) AND e.invocation_id IN ({}) AND n.kind='node' AND n.status='failed' \
             AND n.error_code=$1 AND n.started_at IS NULL",
            Parameter::placeholders(2..=count + 1),
            Parameter::placeholders(count + 2..=2 * count + 1)
        ),
        std::iter::once(Parameter::Text(MISSING_SECRET_ERROR_CODE.into()))
            .chain(possible.iter().copied().map(Parameter::Id))
            .chain(possible.iter().map(|run| Parameter::Text(format!("scheduler/{run}"))))
            .collect(),
    )
    .await?;
    let mut messages: BTreeMap<(Uuid, String), String> = BTreeMap::new();
    for row in rows {
        let (Ok(run), Some(key), Some(invocation), Ok(Some(message))) = (
            serde_json::from_value::<Uuid>(row["run_id"].clone()),
            row["node_key"].as_str(),
            row["invocation_id"].as_str(),
            finished_failure::<C>(&row["payload"]).map(|(message, _)| message),
        ) else {
            continue;
        };
        if invocation == format!("scheduler/{run}")
            && message.starts_with(MISSING_SECRET_PREFIX)
            && message.contains(MISSING_SECRET_PHRASE)
        {
            messages.insert((run, key.to_owned()), message);
        }
    }
    for run in &mut runs {
        let run_id = run.run_id();
        for node in run.nodes_mut() {
            node.set_missing_secret(messages.remove(&(run_id, node.node_key().to_owned())));
        }
    }
    Ok((transaction, runs))
}

/// A node that failed before it started, with the missing-secret code.
fn failed_unstarted_for_a_secret(node: &impl ListedNodeFields) -> bool {
    node.started_at().is_none() && node.error_code() == Some(MISSING_SECRET_ERROR_CODE)
}
