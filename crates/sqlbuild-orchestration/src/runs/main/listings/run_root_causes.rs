//! What held a run back: a group run's root failures, or for a member that ended blocked, the ones that held it back, with its node counts.

use uuid::Uuid;

use crate::run_core::group_outcomes::models::RunRootCauses;
use crate::run_core::runs::_helpers::groups::root_failures::root_failures;
use crate::run_core::runs::constants::RUN_FAILURE_NODE_LIMIT;
use crate::run_core::runs::models::RunKind;
use dagnet_server::groups::models::RunStatus;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Empty root failures for a run that is neither a group run nor a blocked member; an unknown run reads as one with no nodes.
pub(crate) async fn run_root_causes(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, RunRootCauses), ControlError> {
    let invalid = |error: serde_json::Error| ControlError::Invalid(error.to_string());
    let (transaction, rows) = query(
        transaction,
        "SELECT r.kind, r.job_key, r.parent_run_id, r.status, \
         (SELECT COUNT(*) FROM {prefix}run_nodes n WHERE n.run_id=r.run_id AND n.kind='node' AND n.status='failed') AS failed, \
         (SELECT COUNT(*) FROM {prefix}run_nodes n WHERE n.run_id=r.run_id AND n.kind='node' AND n.status='skipped') AS skipped, \
         (SELECT COUNT(*) FROM {prefix}run_nodes n WHERE n.run_id=r.run_id AND n.kind='node' AND n.status='skipped' \
          AND r.parent_run_id IS NOT NULL AND n.skipped_because_of IS NOT NULL AND NOT EXISTS \
          (SELECT 1 FROM {prefix}run_nodes o WHERE o.run_id=n.run_id AND o.node_key=n.skipped_because_of)) AS upstream \
         FROM {prefix}runs r WHERE r.run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let Some(run) = rows.into_iter().next() else {
        return Ok((transaction, RunRootCauses::default()));
    };
    let kind: RunKind = serde_json::from_value(run["kind"].clone()).map_err(invalid)?;
    let status: RunStatus = serde_json::from_value(run["status"].clone()).map_err(invalid)?;
    let parent: Option<Uuid> =
        serde_json::from_value(run["parent_run_id"].clone()).map_err(invalid)?;
    let (mut transaction, mut roots) = (transaction, Vec::new());
    if kind == RunKind::JobGroup {
        (transaction, roots) =
            root_failures::<crate::runs::models::SqlRunHost>(transaction, run_id).await?;
    } else if let (RunStatus::Blocked, Some(parent), Some(job)) =
        (status, parent, run["job_key"].as_str())
    {
        (transaction, roots) =
            root_failures::<crate::runs::models::SqlRunHost>(transaction, parent).await?;
        roots.retain(|root| root.blocked_jobs.iter().any(|blocked| blocked == job));
    }
    let root_failure_count = i64::try_from(roots.len()).unwrap_or(i64::MAX);
    roots.truncate(usize::try_from(RUN_FAILURE_NODE_LIMIT).unwrap_or_default());
    let count = |column: &str| run[column].as_i64().unwrap_or_default();
    Ok((
        transaction,
        RunRootCauses {
            root_failures: roots,
            root_failure_count,
            failed_node_count: count("failed"),
            skipped_node_count: count("skipped"),
            upstream_skipped_node_count: count("upstream"),
        },
    ))
}
