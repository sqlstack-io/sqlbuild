//! Freeze what a run of one published job executes, for manual, sensor and scheduled requests alike.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::declarations::types::JobDefinition;
use crate::run_core::runs::models::RunKind;
use crate::runs::models::{FrozenJobInputs, RunCommand};
use crate::snapshots::main::write_sets::job_write_set::job_write_set;
use crate::snapshots::main::write_sets::target_write_set::target_write_set;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// A group owns no writers: its members resolve them together. Other jobs freeze their own writers, or every writer of the target for a janitor job.
pub(crate) async fn frozen_job_inputs(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
    (kind, job): (RunKind, &JobDefinition),
) -> Result<(ControlTransaction, FrozenJobInputs), ControlError> {
    let command: RunCommand = job.work.command();
    let settings: BTreeMap<String, serde_json::Value> = job.work.run_settings(&job.settings);
    let (transaction, write_set) = if kind == RunKind::JobGroup {
        (transaction, Default::default())
    } else if command == RunCommand::Janitor {
        target_write_set(transaction, snapshot_id).await?
    } else {
        job_write_set(transaction, snapshot_id, (&job.selection, &settings)).await?
    };
    Ok((
        transaction,
        FrozenJobInputs {
            command,
            settings,
            write_set,
        },
    ))
}
