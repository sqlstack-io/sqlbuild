//! Live view permission over the whole target and one check's results, newest first.

use uuid::Uuid;

use crate::authorization::models::DefaultRole;
use crate::snapshots::main::reads::listing_read::listing_read;
use crate::warehouse_history::_helpers::checks::check_results;
use crate::warehouse_history::models::CheckResult;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

pub async fn read_person_check(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (location_id, target, binding_key): (Uuid, &str, &str),
    (limit, default_role): (u32, DefaultRole),
) -> Result<Vec<CheckResult>, ControlError> {
    let rows = listing_read(
        store,
        (credentials, default_role),
        (location_id, target),
        |transaction, _| check_results(transaction, (location_id, target, binding_key), limit),
    )
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| CheckResult::new(row.event_id, row.record, row.ignored))
        .collect())
}
