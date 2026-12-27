//! Live view permission and a bounded namespace page share the same transaction.

use crate::authorization::models::Action;
use uuid::Uuid;

use crate::warehouse_metadata::_helpers::catalog::read_catalog_page;
use crate::warehouse_metadata::models::{CatalogPage, CatalogQuery};
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::listing_read::listing_read;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

pub async fn read_person_catalog(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    (location_id, target, options): (Uuid, &str, &CatalogQuery),
    default_role: DefaultRole,
) -> Result<CatalogPage, ControlError> {
    let page = listing_read::<Action, _, _>(
        store,
        ((context, credentials), default_role),
        (location_id, target),
        |transaction, _| read_catalog_page(transaction, (location_id, target), options),
    )
    .await?;
    Ok(page)
}
