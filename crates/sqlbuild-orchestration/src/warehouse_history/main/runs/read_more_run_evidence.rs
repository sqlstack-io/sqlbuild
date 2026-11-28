//! A further part of a run read that `read_run_evidence` authorized and audited, such as the next
//! batch of a download: authorized again in the transaction that reads it, and not audited again.

use uuid::Uuid;

use crate::credentials::models::{Action, AuditContext, DefaultRole};
use crate::store::errors::ControlError;
use crate::store::main::commit::commit;
use crate::store::models::{ControlStore, ControlTransaction};
use crate::warehouse_history::_helpers::run_recall::begin_run_recall;

/// `None` when the run is no longer in the location and target; a person who lost the permission is
/// refused, and the refusal audited, as on the first read.
pub(crate) async fn read_more_run_evidence<T>(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (run, default_role, action): ((Uuid, &str, Uuid), DefaultRole, Action),
    read: impl AsyncFnOnce(ControlTransaction) -> Result<(ControlTransaction, T), ControlError>,
) -> Result<Option<T>, ControlError> {
    let Some((transaction, _, _)) =
        begin_run_recall(store, credentials, run, (default_role, Some(action))).await?
    else {
        return Ok(None);
    };
    let (transaction, result) = read(transaction).await?;
    commit(transaction).await?;
    Ok(Some(result))
}
