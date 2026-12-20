//! Metadata reads hold live permission checks and results in the same transaction.

use uuid::Uuid;

use crate::authorization::models::DefaultRole;
use crate::runs::_helpers::lifecycle::reads::run_family_in;
use crate::runs::_helpers::lifecycle::withheld_vars::shown_runs;
use crate::runs::models::RunFamily;
use crate::snapshots::main::reads::listing_read::listing_read;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// A run and the runs its page shows beside it, changed since version `since`, or all of them without one; `None` when the run is not in this location and target. Authorization runs first either way.
pub async fn list_person_run_family(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    ((location_id, target, run_id), since): ((Uuid, &str, Uuid), Option<i64>),
    default_role: DefaultRole,
) -> Result<Option<RunFamily>, ControlError> {
    listing_read(
        store,
        ((context, credentials), default_role),
        (location_id, target),
        |transaction, nodes| async move {
            let (transaction, family) =
                run_family_in(transaction, (location_id, target), (run_id, since)).await?;
            let Some(mut family) = family else {
                return Ok((transaction, None));
            };
            let (transaction, shown) = shown_runs(
                transaction,
                credentials,
                (location_id, target, nodes),
                family.runs,
            )
            .await?;
            family.runs = shown;
            Ok((transaction, Some(family)))
        },
    )
    .await
}
