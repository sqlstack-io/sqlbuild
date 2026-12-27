//! Live View authority and bounded historical estimates share one read transaction.

use crate::authorization::models::Action;
use uuid::Uuid;

use crate::warehouse_metadata::_helpers::statistics::read_statistics_page;
use crate::warehouse_metadata::models::{StatisticsPage, StatisticsQuery, StatisticsRetention};
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::listing_read::listing_read;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

pub async fn read_person_statistics(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    (location_id, target, options): (Uuid, &str, &StatisticsQuery),
    (default_role, retention): (DefaultRole, StatisticsRetention),
) -> Result<StatisticsPage, ControlError> {
    let page = listing_read::<Action, _, _>(
        store,
        ((context, credentials), default_role),
        (location_id, target),
        |transaction, _| {
            read_statistics_page(transaction, (location_id, target), (options, retention))
        },
    )
    .await?;
    Ok(page)
}
