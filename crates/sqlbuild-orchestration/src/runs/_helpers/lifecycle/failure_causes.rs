//! Why each failed run failed outside any node, as its `run_failed` event says, with the run's status reason as the message: an invocation's own error text can quote warehouse data, so only reads gated by view.evidence show it.

use std::collections::BTreeSet;

use uuid::Uuid;

use crate::runs::_helpers::lifecycle::run_failure::failure_cause;
use crate::runs::models::RunRecord;
use crate::warehouse_history::main::runs::read_run_failure_recalls::read_run_failure_recalls;
use dagnet_server::groups::models::RunStatus;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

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
            "SELECT DISTINCT run_id FROM {{prefix}}run_nodes WHERE kind='node' AND status='failed' \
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
    let (transaction, mut recalls) =
        read_run_failure_recalls(transaction, (&unexplained, 0)).await?;
    for run in runs.iter_mut() {
        let Some(mut recall) = recalls.remove(&run.run_id) else {
            continue;
        };
        if let Some((_, message)) = recall.invocation_error.as_mut() {
            *message = None;
        }
        run.failure = failure_cause(
            (run.launched_at.is_none(), run.started_at.is_none()),
            (0, run.status_reason.as_deref(), None),
            &recall,
        );
    }
    Ok(transaction)
}
