//! Installation API reads never mix locations or targets.

use uuid::Uuid;

use crate::runs::_helpers::lifecycle::withheld_vars::shown_run;
use crate::runs::models::{RunListing, RunRecord, SqlRunHost};
use dagnet_server::runs::main::lifecycle::list_runs_in::list_runs_in;
use dagnet_server::runs::types::RunsListing;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// Return recent projected runs, and a marker for each row of them that can't be read; per-run events remain in Recall. An installation token is no person who holds view.sql, so variables show by name only.
pub async fn list_runs(
    store: &ControlStore,
    (location_id, target): (Uuid, &str),
    limit: u32,
) -> Result<RunListing, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, (runs, unreadable)) = list_runs_in::<SqlRunHost>(
        transaction,
        (location_id, target),
        RunsListing::Newest(limit, None),
    )
    .await?;
    commit(transaction).await?;
    let runs: Vec<RunRecord> = runs.into_iter().map(|run| shown_run(run, false)).collect();
    Ok(RunListing { runs, unreadable })
}
