//! A person's read of one run: authorized against the run's row first, then read in that transaction.

use std::future::Future;

use uuid::Uuid;

use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::row_in_target::row_in_target;
use dagnet_server::access::models::TargetRow;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, ControlTransaction};

/// `None` when the run is not in this location and target; authorization runs first either way.
pub(in crate::runs) async fn person_run_read<T, Read, Reading>(
    store: &ControlStore,
    (person, (location_id, target, run_id)): ((&AuditContext, Uuid), (Uuid, &str, Uuid)),
    default_role: DefaultRole,
    read: Read,
) -> Result<Option<T>, ControlError>
where
    Read: FnOnce(ControlTransaction, Uuid) -> Reading,
    Reading: Future<Output = Result<(ControlTransaction, T), ControlError>>,
{
    let Some(transaction) = row_in_target::<crate::authorization::models::Action>(
        store,
        person,
        ((location_id, target), TargetRow::Run(run_id)),
        default_role,
    )
    .await?
    else {
        return Ok(None);
    };
    let (transaction, value) = read(transaction, run_id).await?;
    commit(transaction).await?;
    Ok(Some(value))
}
