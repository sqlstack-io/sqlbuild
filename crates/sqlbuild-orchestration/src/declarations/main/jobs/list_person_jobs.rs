//! A person lists jobs only with view on every current node of the target, like triggers.

use uuid::Uuid;

use crate::declarations::_helpers::reads::jobs_in;
use crate::declarations::models::JobRecord;
use crate::snapshots::main::reads::listing_read::listing_read;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::declarations::models::ServerPoolCaps;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

pub async fn list_person_jobs(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    (location_id, target): (Uuid, &str),
    (default_role, caps): (DefaultRole, &ServerPoolCaps),
) -> Result<Vec<JobRecord>, ControlError> {
    let pool_caps = caps.on((location_id, target));
    let jobs = listing_read(
        store,
        ((context, credentials), default_role),
        (location_id, target),
        |transaction, _| jobs_in(transaction, (location_id, target), &pool_caps),
    )
    .await?;
    Ok(jobs)
}
