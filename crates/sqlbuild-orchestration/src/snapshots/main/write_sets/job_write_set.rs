//! Resolve a job's physical writers from its pinned snapshot.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use uuid::Uuid;

use crate::snapshots::main::write_sets::job_write_sets::job_write_sets;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Selected writers, the managed sources a build loads, and loader chains of sources selected models read; a selected source runs only its own loader.
pub(crate) async fn job_write_set(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
    job: (&BTreeSet<String>, &BTreeMap<String, Value>),
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    let (transaction, mut written) = job_write_sets(transaction, snapshot_id, &[job]).await?;
    let written = written
        .pop()
        .ok_or_else(|| ControlError::Invalid("a job resolves one write set".into()))?;
    Ok((transaction, written))
}
