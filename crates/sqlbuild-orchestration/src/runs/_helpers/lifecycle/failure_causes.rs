//! Why each failed run failed outside any node, read from its events as its `run_failed` event says.

use std::collections::BTreeSet;

use uuid::Uuid;

use crate::runs::_helpers::lifecycle::run_failure::failure_cause;
use crate::runs::models::{RunRecord, RunStatus};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};
use crate::warehouse_history::main::runs::read_run_failure_recalls::read_run_failure_recalls;

/// Set `failure` on each failed run; failed nodes are counted in one statement, and Recall is read in one batch for runs without any.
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
    let placeholders: Vec<String> = (1..=failed.len())
        .map(|index| format!("${index}"))
        .collect();
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT DISTINCT run_id FROM sqb_run_nodes WHERE kind='node' AND status='failed' \
             AND run_id IN ({})",
            placeholders.join(", ")
        ),
        failed.iter().copied().map(Parameter::Id).collect(),
    )
    .await?;
    let mut unexplained: BTreeSet<Uuid> = failed.iter().copied().collect();
    for row in rows {
        let run_id = Uuid::parse_str(row["run_id"].as_str().unwrap_or_default())
            .map_err(|error| ControlError::Schema(format!("stored run ID: {error}")))?;
        unexplained.remove(&run_id);
    }
    let unexplained: Vec<Uuid> = unexplained.into_iter().collect();
    let (transaction, recalls) = read_run_failure_recalls(transaction, (&unexplained, 0)).await?;
    for run in runs.iter_mut() {
        let Some(recall) = recalls.get(&run.run_id) else {
            continue;
        };
        run.failure = failure_cause(
            (run.launched_at.is_none(), run.started_at.is_none()),
            (0, run.status_reason.as_deref()),
            recall,
        );
    }
    Ok(transaction)
}
