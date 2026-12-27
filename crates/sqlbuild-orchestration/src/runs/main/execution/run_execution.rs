//! Read the immutable execution contract only for the run's currently active claim.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::declarations::main::definitions::frozen_definitions::frozen_definitions;
use crate::discovered_sets::constants::DISCOVERED_DOCUMENT;
use crate::runs::models::{ExecutionMetadata, RunClaim, RunExecution, RunRequest};
use dagnet_server::discovered_sets::types::DiscoveredSets;
use dagnet_server::lost_runs::models::StaleClaimTimeout;
use dagnet_server::runs::main::claims::job_group_key::job_group_key;
use dagnet_server::runs::main::claims::waiting_nodes::waiting_nodes;
use dagnet_server::runs::main::groups::upstream_outcomes::upstream_outcomes;
use dagnet_server::runs::main::lifecycle::held_takeovers::held_takeovers;
use dagnet_server::runs::models::RunKind;
use dagnet_server::snapshots::main::read_snapshot_documents::read_snapshot_documents;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};

/// A redeploy cannot change a claimed run's code or environment expectations.
pub async fn run_execution(
    store: &ControlStore,
    (run_id, claim_id): (Uuid, Uuid),
    stale_claim_timeout: StaleClaimTimeout,
) -> Result<Option<RunExecution>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, rows) = query(
        transaction,
        "SELECT r.request_json, s.environment_hash, s.sqb_version, r.claimed_at FROM {prefix}runs r \
         JOIN {prefix}snapshots s ON s.snapshot_id=r.snapshot_id \
         WHERE r.run_id=$1 AND r.worker_instance=$2",
        vec![Parameter::Id(run_id), Parameter::Id(claim_id)],
    )
    .await?;
    let Some(row) = rows.into_iter().next() else {
        commit(transaction).await?;
        return Ok(None);
    };
    let metadata: ExecutionMetadata = decode_row(row)?;
    let (transaction, rows) = query(
        transaction,
        "SELECT node_key, node_hash FROM {prefix}snapshot_nodes WHERE snapshot_id=$1",
        vec![Parameter::Id(metadata.request_json.snapshot_id)],
    )
    .await?;
    let node_hashes: BTreeMap<String, String> = rows
        .into_iter()
        .map(|row| {
            let fields: BTreeMap<String, String> = decode_row(row)?;
            Ok((fields["node_key"].clone(), fields["node_hash"].clone()))
        })
        .collect::<Result<_, ControlError>>()?;
    let (transaction, upstream_outcomes) =
        upstream_outcomes::<crate::runs::models::SqlRunHost>(transaction, &metadata.request_json)
            .await?;
    let (transaction, waiting_nodes) = waiting_nodes(transaction, run_id).await?;
    let (transaction, takeovers) = held_takeovers::<crate::runs::models::RunChange>(
        transaction,
        (&metadata.request_json, stale_claim_timeout),
        &waiting_nodes,
    )
    .await?;
    let (transaction, job_group_key) =
        job_group_key(transaction, metadata.request_json.parent_run_id).await?;
    let (transaction, mut documents) = read_snapshot_documents(
        transaction,
        metadata.request_json.snapshot_id,
        Some(&[DISCOVERED_DOCUMENT]),
    )
    .await?;
    let (transaction, (job_select, job_exclude)) =
        written_job_selectors(transaction, &metadata.request_json).await?;
    commit(transaction).await?;
    let discovered: DiscoveredSets = documents
        .remove(DISCOVERED_DOCUMENT)
        .map(serde_json::from_value)
        .transpose()
        .map_err(|error| ControlError::Invalid(error.to_string()))?
        .unwrap_or_default();
    Ok(Some(RunExecution {
        claim: RunClaim {
            claim_id,
            request: metadata.request_json,
            job_group_key,
        },
        environment_hash: metadata.environment_hash,
        sqb_version: metadata.sqb_version,
        claimed_at: Some(metadata.claimed_at),
        node_hashes,
        upstream_outcomes,
        discovered,
        waiting_nodes,
        takeovers,
        job_select,
        job_exclude,
    }))
}

/// A job run's `select` and `exclude` as its snapshot recorded them; none for other runs.
async fn written_job_selectors(
    transaction: ControlTransaction,
    request: &RunRequest,
) -> Result<(ControlTransaction, (Option<String>, Option<String>)), ControlError> {
    let Some(job) = request
        .job_key
        .as_ref()
        .filter(|_| request.kind == RunKind::Job)
    else {
        return Ok((transaction, (None, None)));
    };
    let (transaction, mut frozen) = frozen_definitions(transaction, [request.snapshot_id]).await?;
    let written = frozen
        .take(request.snapshot_id)?
        .jobs
        .get(job)
        .map(|job| (job.select.clone(), job.exclude.clone()));
    Ok((transaction, written.unwrap_or_default()))
}
