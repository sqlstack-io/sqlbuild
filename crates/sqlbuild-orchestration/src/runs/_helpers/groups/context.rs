//! Group membership and failure policy from the parent's publication; a retried member counts once, and a member whose stored request doesn't decode counts by its own columns.

use uuid::Uuid;

use crate::declarations::main::frozen_definitions::frozen_definitions;
use crate::runs::_helpers::lifecycle::unreadable::unreadable_run_id;
use crate::runs::constants::SUPERSEDED_CHILD;
use crate::runs::models::{JobGroupContext, JobGroupRun, UnreadableMember};
use crate::store::errors::ControlError;
use crate::store::main::{decode_row::decode_row, query::query};
use crate::store::models::{ControlTransaction, Parameter};

pub(crate) async fn load_group(
    transaction: ControlTransaction,
    parent_id: Uuid,
) -> Result<(ControlTransaction, JobGroupContext), ControlError> {
    let (transaction, rows) = query(transaction,
        "SELECT r.request_json, r.queued_at, r.started_at, r.status, r.cancel_requested_at, r.node_counts_json, r.ignored_audit_failures, r.worker_instance FROM sqb_runs r \
         WHERE r.run_id=$1 AND r.kind='group'",
        vec![Parameter::Id(parent_id)]).await?;
    let parent: JobGroupRun = decode_row(
        rows.into_iter()
            .next()
            .ok_or_else(|| ControlError::Invalid("group run is missing".into()))?,
    )?;
    let (transaction, rows) = query(transaction,
        &format!("SELECT r.run_id, r.job_key, r.request_json, r.queued_at, r.status, r.cancel_requested_at, r.node_counts_json, r.ignored_audit_failures, r.worker_instance FROM sqb_runs r \
         WHERE r.parent_run_id=$1 AND NOT {SUPERSEDED_CHILD} ORDER BY r.run_id"),
        vec![Parameter::Id(parent_id)]).await?;
    let (mut children, mut unreadable) = (Vec::new(), Vec::new());
    for row in rows {
        match decode_row::<JobGroupRun>(row.clone()) {
            Ok(child) => children.push(child),
            Err(ControlError::Invalid(detail)) => {
                if unreadable_run_id(&row, &detail).is_some() {
                    unreadable.push(decode_row::<UnreadableMember>(row)?);
                }
            }
            Err(error) => return Err(error),
        }
    }
    let (transaction, mut frozen) =
        frozen_definitions(transaction, [parent.request_json.snapshot_id]).await?;
    let definitions = frozen.take(parent.request_json.snapshot_id);
    let definitions = definitions?;
    Ok((
        transaction,
        JobGroupContext {
            parent,
            children,
            unreadable,
            definitions,
        },
    ))
}
