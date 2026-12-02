//! Freeze what a run of one published job executes, for manual, sensor and scheduled requests alike.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::declarations::models::JobDefinition;
use crate::runs::models::{FrozenJobInputs, RunCommand};
use crate::snapshots::main::write_sets::job_write_set::job_write_set;
use crate::snapshots::main::write_sets::target_write_set::target_write_set;
use crate::store::errors::ControlError;
use crate::store::models::ControlTransaction;

/// A build job's settings and writers; a clone job's command flags and selected writers; a janitor job's flags and every writer of its target.
pub(crate) async fn frozen_job_inputs(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
    job: &JobDefinition,
) -> Result<(ControlTransaction, FrozenJobInputs), ControlError> {
    let command: RunCommand = job.work.command();
    let settings: BTreeMap<String, serde_json::Value> = if job.work.is_build() {
        job.settings.clone()
    } else {
        job.work.settings()
    };
    let (transaction, write_set) = if command == RunCommand::Janitor {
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
