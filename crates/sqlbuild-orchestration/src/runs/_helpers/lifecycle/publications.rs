//! Index each published snapshot once for planning; snapshots never change, so later requests reuse the index.

use std::future::Future;
use std::sync::{Arc, Mutex};

use tokio::sync::OnceCell;
use uuid::Uuid;

use crate::authorization::main::decisions::authorize_person::authorize_person;
use crate::credentials::models::{Action, AuditContext, DefaultRole, PermissionScope};
use crate::declarations::main::definitions::frozen_definitions::frozen_definitions;
use crate::runs::constants::PUBLICATIONS_PER_TARGET;
use crate::runs::main::requests::published_planner_inputs::published_planner_inputs;
use crate::runs::types::CommandPlanner;
use crate::runs::types::SnapshotSlots;
use crate::snapshots::main::reads::read_current_record::read_current_record;
use crate::snapshots::main::reads::read_snapshot_keys::read_snapshot_keys;
use crate::snapshots::main::reads::snapshot_cell::snapshot_cell;
use crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes;
use crate::snapshots::main::write_sets::writer_nodes::writer_nodes;
use crate::snapshots::models::CachedPublication;
use crate::snapshots::models::SnapshotRecord;
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit};
use crate::store::models::{ControlStore, ControlTransaction, TransactionMode};

/// Every kind planning reads a definition of; macros and scenarios are neither selected nor written, and audits are selected but write nothing.
const PLANNED_KINDS: [&str; 10] = [
    "model", "source", "seed", "udf", "table_fn", "load", "asset", "loader", "check", "sql_test",
];

/// The target's current snapshot and its prepared publication, or `None` before its first publication.
pub(crate) async fn current_publication(
    transaction: ControlTransaction,
    planner: &dyn CommandPlanner,
    (location_id, target): (Uuid, &str),
) -> Result<
    (
        ControlTransaction,
        Option<(SnapshotRecord, Arc<CachedPublication>)>,
    ),
    ControlError,
> {
    let (transaction, snapshot) = read_current_record(transaction, (location_id, target)).await?;
    let Some(snapshot) = snapshot else {
        return Ok((transaction, None));
    };
    let (transaction, publication) = cached_publication(
        transaction,
        planner,
        ((location_id, target), snapshot.snapshot_id),
    )
    .await?;
    Ok((transaction, Some((snapshot, publication))))
}

/// The current publication for a person with view on every one of its nodes, as the node catalog requires; a denial is audited.
pub(crate) async fn viewed_publication(
    store: &ControlStore,
    (planner, credentials): (&dyn CommandPlanner, (&AuditContext, Uuid)),
    (location_id, target): (Uuid, &str),
    default_role: DefaultRole,
) -> Result<Option<(SnapshotRecord, Arc<CachedPublication>)>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, current) =
        current_publication(transaction, planner, (location_id, target)).await?;
    let scope = PermissionScope {
        action: Action::View,
        location_id: Some(location_id),
        target: Some(target.into()),
        nodes: current
            .as_ref()
            .map(|(_, publication)| publication.node_keys.clone())
            .unwrap_or_default(),
    };
    let (transaction, _) = authorize_person(transaction, credentials, &scope, default_role).await?;
    commit(transaction).await?;
    Ok(current)
}

/// One snapshot's prepared publication, read from the store only by the first request that needs it.
pub(crate) async fn cached_publication(
    transaction: ControlTransaction,
    planner: &dyn CommandPlanner,
    ((location_id, target), snapshot_id): ((Uuid, &str), Uuid),
) -> Result<(ControlTransaction, Arc<CachedPublication>), ControlError> {
    cached(
        &planner.publications().slots,
        ((location_id, target.to_owned()), snapshot_id),
        transaction,
        |transaction| read_publication(transaction, planner, snapshot_id),
    )
    .await
}

/// The publication cached for `snapshot_id`, built once with `build` while concurrent callers wait; a failed build caches nothing.
pub(crate) async fn cached<S, F, Fut>(
    slots: &Mutex<SnapshotSlots>,
    key: ((Uuid, String), Uuid),
    state: S,
    build: F,
) -> Result<(S, Arc<CachedPublication>), ControlError>
where
    F: FnOnce(S) -> Fut,
    Fut: Future<Output = Result<(S, CachedPublication), ControlError>>,
{
    let cell = slot(slots, key);
    let mut state = Some(state);
    let value = cell
        .get_or_try_init(|| async {
            let given = state
                .take()
                .ok_or_else(|| ControlError::Invalid("publication state already taken".into()))?;
            let (returned, value) = build(given).await?;
            state = Some(returned);
            Ok::<_, ControlError>(Arc::new(value))
        })
        .await?
        .clone();
    let state =
        state.ok_or_else(|| ControlError::Invalid("publication state already taken".into()))?;
    Ok((state, value))
}

/// The snapshot's cell, marked most recently used; adding one evicts its scope's least recently used beyond the limit.
fn slot(
    slots: &Mutex<SnapshotSlots>,
    (scope, snapshot_id): ((Uuid, String), Uuid),
) -> Arc<OnceCell<Arc<CachedPublication>>> {
    snapshot_cell(slots, (scope, snapshot_id), PUBLICATIONS_PER_TARGET)
}

/// Read what planning needs from one snapshot and index it with the planner.
async fn read_publication(
    transaction: ControlTransaction,
    planner: &dyn CommandPlanner,
    snapshot_id: Uuid,
) -> Result<(ControlTransaction, CachedPublication), ControlError> {
    let (transaction, node_keys) = read_snapshot_keys(transaction, snapshot_id).await?;
    let nodes = snapshot_nodes(&transaction.store, snapshot_id).await?;
    let (transaction, mut frozen) = frozen_definitions(transaction, [snapshot_id]).await?;
    let definitions = frozen.take(snapshot_id);
    let definitions = definitions?;
    let preparer = planner.preparer();
    let (prepared, writers) = tokio::task::spawn_blocking(move || {
        let (resources, jobs) = published_planner_inputs(&nodes, definitions);
        let planned = nodes
            .iter()
            .filter(|(_, node)| PLANNED_KINDS.contains(&node.kind.as_str()));
        (preparer(resources, jobs), writer_nodes(planned))
    })
    .await?;
    Ok((
        transaction,
        CachedPublication {
            prepared,
            writers,
            node_keys,
        },
    ))
}
