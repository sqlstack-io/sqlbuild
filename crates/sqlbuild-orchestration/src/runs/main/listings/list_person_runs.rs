//! Metadata reads hold live permission checks and results in the same transaction.

use dagnet_server::runs::types::RunsListing;
use uuid::Uuid;

use crate::runs::_helpers::lifecycle::reads::list_runs_in;
use crate::runs::_helpers::lifecycle::withheld_vars::shown_runs;
use crate::runs::models::RunListing;
use crate::snapshots::main::reads::listing_read::listing_read;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

pub async fn list_person_runs(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    (location_id, target, listing): (Uuid, &str, RunsListing),
    default_role: DefaultRole,
) -> Result<RunListing, ControlError> {
    let runs = listing_read(
        store,
        ((context, credentials), default_role),
        (location_id, target),
        |transaction, nodes| async move {
            let (transaction, mut runs) =
                list_runs_in(transaction, (location_id, target), listing).await?;
            let (transaction, shown) = shown_runs(
                transaction,
                credentials,
                (location_id, target, nodes),
                runs.runs,
            )
            .await?;
            runs.runs = shown;
            Ok((transaction, runs))
        },
    )
    .await?;
    Ok(runs)
}
