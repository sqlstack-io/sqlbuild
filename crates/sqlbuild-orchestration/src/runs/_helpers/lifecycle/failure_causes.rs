//! Why each failed run failed outside any node, read from its events as its `run_failed` event says.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::runs::_helpers::lifecycle::run_failure::failure_cause;
use crate::runs::models::{RunRecord, RunStatus};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};
use crate::warehouse_history::main::runs::read_run_failure_recall::read_run_failure_recall;

/// Set `failure` on each failed run; its failed nodes are counted in one statement, and recall is read only for runs without any.
pub(crate) async fn failure_causes(
    transaction: ControlTransaction,
    runs: &mut [RunRecord],
) -> Result<ControlTransaction, ControlError> {
    let failed: Vec<Uuid> = runs
        .iter()
        .filter(|run| run.status == RunStatus::Failed)
        .map(|run| run.run_id)
        .collect();
    if failed.is_empty() {
        return Ok(transaction);
    }
    let placeholders: Vec<String> = (1..=failed.len()).map(|index| format!("${index}")).collect();
    let (mut transaction, rows) = query(
        transaction,
        &format!(
            "SELECT run_id, COUNT(*) AS count FROM sqb_run_nodes WHERE kind='node' AND status='failed' \
             AND run_id IN ({}) GROUP BY run_id",
            placeholders.join(", ")
        ),
        failed.iter().copied().map(Parameter::Id).collect(),
    )
    .await?;
    let mut failed_nodes: BTreeMap<Uuid, i64> = BTreeMap::new();
    for row in rows {
        let run_id = Uuid::parse_str(row["run_id"].as_str().unwrap_or_default())
            .map_err(|error| ControlError::Schema(format!("stored run ID: {error}")))?;
        failed_nodes.insert(run_id, row["count"].as_i64().unwrap_or_default());
    }
    for run in runs
        .iter_mut()
        .filter(|run| run.status == RunStatus::Failed)
    {
        let failed_node_count = failed_nodes.get(&run.run_id).copied().unwrap_or_default();
        if failed_node_count > 0 {
            continue;
        }
        let recall;
        (transaction, recall) = read_run_failure_recall(transaction, (run.run_id, 0)).await?;
        run.failure = failure_cause(
            (run.launched_at.is_none(), run.started_at.is_none()),
            (failed_node_count, run.status_reason.as_deref()),
            &recall,
        );
    }
    Ok(transaction)
}
