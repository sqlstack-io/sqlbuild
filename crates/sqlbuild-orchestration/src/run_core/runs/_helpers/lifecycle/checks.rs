//! Checks, audits and SQL tests are recorded beside nodes as they run. A selected audit joins the frozen execution selection but has no pending row: its check facts create it.

use dagnet_server::runs::constants::NODE_RUNNING;

use crate::run_core::runs::models::ChangeView;
use crate::run_core::runs::models::NodeOutcome;
use crate::run_core::runs::types::{ChangeRequestFields, RunChangeKind};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub(crate) async fn check_execution_history<R: ChangeRequestFields>(
    transaction: ControlTransaction,
    request: &R,
) -> Result<ControlTransaction, ControlError> {
    let (node_key, outcome) = match request.change().view() {
        ChangeView::CheckStarted { node_key } => (node_key.to_owned(), None),
        ChangeView::CheckFinished { node_key, outcome } => (node_key.to_owned(), Some(outcome)),
        _ => return Err(ControlError::Invalid("check fact required".into())),
    };
    let (transaction, nodes) = query(transaction,
        "SELECT n.node_kind FROM {prefix}runs r JOIN {prefix}snapshot_nodes n ON n.snapshot_id=r.snapshot_id \
         WHERE r.run_id=$1 AND n.node_key=$2 AND n.node_kind IN ('check','audit','sql_test') LIMIT 1",
        vec![Parameter::Id(request.run_id()), Parameter::Text(node_key.clone())]).await?;
    let attached = nodes
        .first()
        .and_then(|row| row["node_kind"].as_str())
        .is_some_and(|kind| {
            node_key
                .strip_prefix(kind)
                .is_some_and(|rest| rest.starts_with(':'))
        });
    if !attached {
        return Err(ControlError::Invalid(
            "check is outside the frozen snapshot".into(),
        ));
    }
    let (transaction, previous) = query(
        transaction,
        "SELECT status FROM {prefix}run_nodes WHERE run_id=$1 AND node_key=$2 AND kind='check'",
        vec![
            Parameter::Id(request.run_id()),
            Parameter::Text(node_key.clone()),
        ],
    )
    .await?;
    let previous = previous.first().and_then(|row| row["status"].as_str());
    let valid = match outcome {
        None => previous.is_none(),
        Some(NodeOutcome::Skipped | NodeOutcome::NotRun) => {
            previous.is_none() || previous == Some(NODE_RUNNING)
        }
        Some(_) => previous == Some(NODE_RUNNING),
    };
    if !valid {
        return Err(ControlError::Invalid(
            "check fact is inconsistent with its execution history".into(),
        ));
    }
    let now = transaction.now;
    let status = outcome.map_or(NODE_RUNNING, |outcome| outcome.as_str());
    let (transaction, _) = query(
        transaction,
        "INSERT INTO {prefix}run_nodes (run_id, node_key, status, writes, started_at, ended_at, kind) \
         VALUES ($1,$2,$3,FALSE,$4,$5,'check') ON CONFLICT (run_id, node_key) \
         DO UPDATE SET status=excluded.status, ended_at=excluded.ended_at",
        vec![
            Parameter::Id(request.run_id()),
            Parameter::Text(node_key.clone()),
            Parameter::Text(status.into()),
            Parameter::OptionalTime(outcome.is_none().then_some(now)),
            Parameter::OptionalTime(outcome.is_some().then_some(now)),
        ],
    )
    .await?;
    Ok(transaction)
}
