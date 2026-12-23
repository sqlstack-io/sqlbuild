//! What a group's failed node rolls up from its members: the error text and phase of the latest attempt that failed it.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::run_core::runs::_helpers::lifecycle::error_text::finished_failure;
use crate::run_core::runs::types::NodeFailure;
use crate::runs::models::RunChange;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Each node a member of group run `parent_id` failed, by key, from the latest member attempt that failed it.
pub(in crate::runs) async fn member_failures(
    transaction: ControlTransaction,
    parent_id: Uuid,
) -> Result<(ControlTransaction, BTreeMap<String, NodeFailure>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT n.node_key, e.payload FROM {prefix}run_nodes n JOIN {prefix}runs r ON r.run_id=n.run_id \
         LEFT JOIN recall_events e ON e.storage_id=n.finished_storage_id \
         WHERE r.parent_run_id=$1 AND n.kind='node' AND n.status='failed' ORDER BY r.queued_at, r.run_id",
        vec![Parameter::Id(parent_id)],
    )
    .await?;
    let mut failures: BTreeMap<String, NodeFailure> = BTreeMap::new();
    for row in rows {
        let key: String = row["node_key"].as_str().unwrap_or_default().to_owned();
        let Ok(failure) = finished_failure::<RunChange>(&row["payload"]) else {
            failures.insert(key, (None, None));
            continue;
        };
        failures.insert(key, failure);
    }
    Ok((transaction, failures))
}
