//! `replace_queued_retries`: a person's rerun takes over the nodes it selects from the queued automatic retries of the same chain of runs: a retry left with no nodes is cancelled, and one left with some builds only those.

use crate::run_core::runs::_helpers::groups::lifecycle::group_change;
use crate::run_core::runs::_helpers::lifecycle::events::append_run_event;
use crate::run_core::runs::_helpers::lifecycle::queued::narrow_queued_run;
use crate::run_core::runs::constants::RETRY_NARROWED_EVENT;
use crate::run_core::runs::types::{RunChangeKind, RunHost, RunRequestFields};
use dagnet_server::runs::constants::RETRY_ACTOR;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use serde_json::json;
use std::collections::BTreeSet;
use uuid::Uuid;

/// A person's rerun takes over the nodes it selects from the queued automatic retries of the same chain of runs: a retry left with no nodes is cancelled, and one left with some builds only those.
pub(crate) async fn replace_queued_retries<H: RunHost>(
    transaction: ControlTransaction,
    rerun: &H::Request,
) -> Result<ControlTransaction, ControlError> {
    let (mut transaction, rows) = query(
        transaction,
        "SELECT request_json FROM {prefix}runs WHERE requested_by=$1 AND status='queued' AND worker_instance IS NULL \
         AND parent_run_id IS NULL AND kind<>'group' AND cancel_requested_at IS NULL AND location_id=$2 AND target=$3 \
         AND run_id<>$4 ORDER BY run_id",
        vec![
            Parameter::Text(RETRY_ACTOR.into()),
            Parameter::Id(rerun.location_id()),
            Parameter::Text(rerun.target().to_owned()),
            Parameter::Id(rerun.run_id()),
        ],
    )
    .await?;
    for row in rows {
        let mut retry: H::Request = serde_json::from_value(row["request_json"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        if retry.chain_run_id().is_none() || retry.chain_run_id() != rerun.chain_run_id() {
            continue;
        }
        let kept: BTreeSet<String> = retry
            .selection()
            .difference(rerun.selection())
            .cloned()
            .collect();
        if kept.len() == retry.selection().len() {
            continue;
        }
        let reason = format!("replaced by rerun {}", rerun.run_id());
        if kept.is_empty() {
            transaction = group_change::<H>(
                transaction,
                (
                    retry.run_id(),
                    H::Change::cancel_requested(RETRY_ACTOR.into(), reason),
                ),
                None,
            )
            .await?;
            continue;
        }
        let (selection, write_set);
        (transaction, (selection, write_set)) = H::rerun_scope(transaction, &retry, &kept).await?;
        let removed: BTreeSet<String> = retry.selection().difference(&selection).cloned().collect();
        if removed.is_empty() {
            continue;
        }
        H::narrow_retry(&mut retry, (selection, write_set));
        let unclaimed;
        (transaction, unclaimed) = narrow_queued_run::<H>(transaction, &retry, &removed).await?;
        if !unclaimed {
            continue;
        }
        let cursor;
        (transaction, cursor) = append_run_event::<H>(
            transaction,
            (
                retry.run_id(),
                Uuid::new_v5(&rerun.run_id(), retry.run_id().as_bytes()),
            ),
            RETRY_NARROWED_EVENT,
            json!({"nodes": removed, "rerun_run_id": rerun.run_id(), "reason": reason}),
        )
        .await?;
        (transaction, _) = query(
            transaction,
            "UPDATE {prefix}runs SET node_set_storage_id=$1, last_event_storage_id=$1 WHERE run_id=$2",
            vec![Parameter::Integer(cursor), Parameter::Id(retry.run_id())],
        )
        .await?;
    }
    Ok(transaction)
}
