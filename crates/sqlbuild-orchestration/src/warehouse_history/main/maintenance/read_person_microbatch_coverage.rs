//! Live view permission over the whole target and one model's recorded microbatch coverage.

use uuid::Uuid;

use crate::credentials::models::{AuditContext, DefaultRole};
use crate::snapshots::main::reads::listing_read::listing_read;
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;
use crate::warehouse_history::_helpers::coverage::microbatch_coverage;
use crate::warehouse_history::models::{CoverageQuery, MicrobatchCoverage};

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
