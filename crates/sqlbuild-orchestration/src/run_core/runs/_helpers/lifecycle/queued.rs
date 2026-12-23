//! Initial run and node rows written when a run is queued; the stored request records whether its own frozen inputs rewrite history.

use std::collections::{BTreeMap, BTreeSet};

use dagnet_server::runs::models::QueuedRun;
use serde_json::{Value, json};

use crate::run_core::runs::_helpers::lifecycle::events::append_run_events;
use crate::run_core::runs::types::{RunHost, RunRequestFields};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use uuid::Uuid;

fn project<H: RunHost>(request: &H::Request) -> QueuedRun<'_> {
    let pending = request
        .selection()
        .iter()
        .filter(|key| !key.starts_with(H::CHECK_KEY_PREFIX))
        .count();
    request.queued_run(pending, stored_request::<H>(request))
}
/// Project only `added` nodes for an extension, or replace the whole selection on a new snapshot.
pub(crate) async fn reproject_queued_run<H: RunHost>(
    transaction: ControlTransaction,
    request: &H::Request,
    added: Option<&BTreeSet<String>>,
) -> Result<(ControlTransaction, bool), ControlError> {
    use dagnet_server::runs::main::queue::refreeze_queued_run::refreeze_queued_run;
    use dagnet_server::runs::main::queue::rewrite_queued_request::rewrite_queued_request;
    let row = project::<H>(request);
    let (transaction, unclaimed) = match added {
        Some(_) => rewrite_queued_request(transaction, row).await?,
        None => refreeze_queued_run(transaction, row).await?,
    };
    if !unclaimed {
        return Ok((transaction, false));
    }
    let added = added.unwrap_or(request.selection());
    Ok((
        insert_pending_nodes::<H>(transaction, &[(request, added)]).await?,
        true,
    ))
}

/// A queued run no worker has claimed no longer selects `removed`: its row takes the new request and their pending nodes go. Whether it was still unclaimed.
pub(crate) async fn narrow_queued_run<H: RunHost>(
    transaction: ControlTransaction,
    request: &H::Request,
    removed: &BTreeSet<String>,
) -> Result<(ControlTransaction, bool), ControlError> {
    dagnet_server::runs::main::queue::narrow_queued_run::narrow_queued_run(
        transaction,
        project::<H>(request),
        removed,
    )
    .await
}

/// A claimed run's frozen request takes the stale inputs found as it starts.
pub(crate) async fn record_stale_reads<H: RunHost>(
    transaction: ControlTransaction,
    request: &H::Request,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, _) = query(
        transaction,
        "UPDATE {prefix}runs SET request_json=$2 WHERE run_id=$1",
        vec![
            Parameter::Id(request.run_id()),
            Parameter::Json(stored_request::<H>(request)),
        ],
    )
    .await?;
    Ok(transaction)
}

/// Each run's listed nodes but audits start pending, with whether the run writes each and its materialization, in statements that do not grow with their number. A selected audit gets its row from its check facts once it runs, as an audit that runs with its node does. Materializations come from each snapshot's shared decode when another reader has made it, otherwise from decoding the listed nodes alone, once per snapshot.
async fn insert_pending_nodes<H: RunHost>(
    transaction: ControlTransaction,
    runs: &[(&H::Request, &BTreeSet<String>)],
) -> Result<ControlTransaction, ControlError> {
    let mut listed: BTreeMap<Uuid, BTreeSet<String>> = BTreeMap::new();
    for (request, nodes) in runs {
        let nodes = nodes
            .iter()
            .filter(|key| !key.starts_with(H::CHECK_KEY_PREFIX));
        listed
            .entry(request.snapshot_id())
            .or_default()
            .extend(nodes.cloned());
    }
    listed.retain(|_, nodes| !nodes.is_empty());
    if listed.is_empty() {
        return Ok(transaction);
    }
    let (transaction, materializations) = H::node_materializations(transaction, &listed).await?;
    let mut rows: Vec<Value> = Vec::new();
    for (request, nodes) in runs {
        let found = materializations.get(&request.snapshot_id());
        for node in nodes
            .iter()
            .filter(|key| !key.starts_with(H::CHECK_KEY_PREFIX))
        {
            let materialization = found.and_then(|found| found.get(node));
            rows.push(json!({"run_id": request.run_id(), "node_key": node, "writes": request.write_set().contains(node), "materialization": materialization}));
        }
    }
    dagnet_server::runs::main::queue::insert_pending_nodes::insert_pending_nodes(transaction, rows)
        .await
}
/// Queue already frozen runs without expanding their membership again.
pub(crate) async fn queue_members<H: RunHost>(
    transaction: ControlTransaction,
    requests: Vec<&H::Request>,
) -> Result<ControlTransaction, ControlError> {
    let transaction = dagnet_server::runs::main::queue::queue_members::queue_members(
        transaction,
        &requests,
        project::<H>,
        append_run_events::<H>,
    )
    .await?;
    let pending: Vec<_> = requests
        .into_iter()
        .map(|request| (request, request.selection()))
        .collect();
    insert_pending_nodes::<H>(transaction, &pending).await
}
/// `request` as its run row stores it: the request, and `rewrite_history` when its own frozen inputs rewrite history.
pub(crate) fn stored_request<H: RunHost>(request: &H::Request) -> Value {
    let mut stored: Value = json!(request);
    if H::rewrites_own_history(request)
        && let Value::Object(fields) = &mut stored
    {
        fields.insert("rewrite_history".to_owned(), Value::Bool(true));
    }
    stored
}
