//! Live view permission over the whole target and one model's recorded microbatch coverage.

use uuid::Uuid;

use crate::authorization::models::DefaultRole;
use crate::snapshots::main::reads::listing_read::listing_read;
use crate::warehouse_history::_helpers::coverage::microbatch_coverage;
use crate::warehouse_history::models::{CoverageQuery, MicrobatchCoverage};
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

pub async fn read_person_microbatch_coverage(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    ((location_id, target), (model, options)): ((Uuid, &str), (&str, &CoverageQuery)),
    default_role: DefaultRole,
) -> Result<Option<MicrobatchCoverage>, ControlError> {
    let coverage = listing_read(
        store,
        (credentials, default_role),
        (location_id, target),
        |transaction, _| {
            microbatch_coverage(
                transaction,
                (location_id, target),
                (model, options.limit.unwrap_or(200)),
            )
        },
    )
    .await?;
    Ok(coverage)
}
