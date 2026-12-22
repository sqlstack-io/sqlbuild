use crate::runs::models::RunRequest;
use crate::snapshots::main::reads::snapshot_database_files::snapshot_database_files;
use dagnet_server::runs::models::LimitWaiter;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
use std::collections::BTreeSet;
use uuid::Uuid;
/// The request a group is admitted with: its own and every child's pools, each at the largest amount.
pub(crate) fn admitted<'a>(
    request: &RunRequest,
    children: impl IntoIterator<Item = &'a RunRequest>,
) -> RunRequest {
    let mut admitted = request.clone();
    for child in children {
        for (pool, slots) in &child.pools {
            let held = admitted.pools.entry(pool.clone()).or_insert(*slots);
            held.amount = held.amount.max(slots.amount);
        }
    }
    admitted
}

/// Queued top-level runs in dispatchable scopes, with the limits each will take. A run whose stored record doesn't decode waits for nothing and holds no one back: claiming fails it, and the queue view names it.
pub(crate) async fn limit_waiters(
    transaction: ControlTransaction,
    eligible: Option<&BTreeSet<(Uuid, String)>>,
) -> Result<(ControlTransaction, Vec<LimitWaiter>), ControlError> {
    dagnet_server::runs::main::queue::limit_waiters::limit_waiters::<RunRequest>(
        transaction,
        eligible,
        snapshot_database_files,
    )
    .await
}
