//! Group membership and failure policy from the parent's publication; a retried member counts once.

use uuid::Uuid;

use crate::declarations::main::frozen_definitions::frozen_definitions;
use crate::runs::constants::SUPERSEDED_CHILD;
use crate::runs::models::{GroupContext, GroupRun};
use crate::store::errors::ControlError;
use crate::store::main::{decode_row::decode_row, query::query};
use crate::store::models::{ControlTransaction, Parameter};

pub(crate) async fn load_group(
    transaction: ControlTransaction,
    parent_id: Uuid,
) -> Result<(ControlTransaction, GroupContext), ControlError> {
    let (transaction, rows) = query(transaction,
        "SELECT r.request_json, r.queued_at, r.status, r.cancel_requested_at, r.node_counts_json, r.ignored_audit_failures, r.worker_instance FROM sqb_runs r \
         WHERE r.run_id=$1 AND r.kind='job_group'",
        vec![Parameter::Id(parent_id)]).await?;
    let parent: GroupRun = decode_row(
        rows.into_iter()
            .next()
            .ok_or_else(|| ControlError::Invalid("group run is missing".into()))?,
    )?;
    let (transaction, rows) = query(transaction,
        &format!("SELECT r.request_json, r.queued_at, r.status, r.cancel_requested_at, r.node_counts_json, r.ignored_audit_failures, r.worker_instance FROM sqb_runs r \
         WHERE r.parent_run_id=$1 AND NOT {SUPERSEDED_CHILD} ORDER BY r.run_id"),
        vec![Parameter::Id(parent_id)]).await?;
    let children = rows.into_iter().map(decode_row).collect::<Result<_, _>>()?;
    let (transaction, mut frozen) =
        frozen_definitions(transaction, [parent.request_json.snapshot_id]).await?;
    let definitions = frozen.take(parent.request_json.snapshot_id);
    let definitions = definitions?;
    Ok((
        transaction,
        GroupContext {
            parent,
            children,
            definitions,
        },
    ))
}
