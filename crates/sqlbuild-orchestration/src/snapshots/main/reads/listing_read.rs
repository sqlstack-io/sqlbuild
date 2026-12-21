//! One read of a target in a transaction where the person may list its current publication, given the current nodes the listing check read.

use std::collections::BTreeSet;
use std::future::Future;

use uuid::Uuid;

use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::authorize_listed_nodes::authorize_listed_nodes;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, ControlTransaction, TransactionMode};

/// Authorize the person to list `(location_id, target)`, run `read` with the target's current nodes, then commit.
pub(crate) async fn listing_read<T, Read>(
    store: &ControlStore,
    (credentials, default_role): ((&AuditContext, Uuid), DefaultRole),
    (location_id, target): (Uuid, &str),
    read: impl FnOnce(ControlTransaction, BTreeSet<String>) -> Read,
) -> Result<T, ControlError>
where
    Read: Future<Output = Result<(ControlTransaction, T), ControlError>>,
{
    let (transaction, _, nodes) = authorize_listed_nodes::<crate::authorization::models::Action>(
        begin(store, TransactionMode::Read).await?,
        credentials,
        (location_id, target),
        default_role,
    )
    .await?;
    let (transaction, value) = read(transaction, nodes).await?;
    commit(transaction).await?;
    Ok(value)
}
