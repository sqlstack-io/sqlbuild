//! A location-wide listing needs view coverage of every node in the current snapshot; the nodes it read come back for checks of the same read.

use std::collections::BTreeSet;

use uuid::Uuid;

use crate::authorization::models::Action;
use crate::authorization::types::PermissionScope;
use dagnet_auth::access::main::decisions::authorize_person::authorize_person;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Authorize the person to list `(location_id, target)`, and return the current snapshot's nodes the decision covered.
pub(crate) async fn authorize_listed_nodes(
    transaction: ControlTransaction,
    credentials: (&AuditContext, Uuid),
    (location_id, target): (Uuid, &str),
    default_role: DefaultRole,
) -> Result<(ControlTransaction, AuditContext, BTreeSet<String>), ControlError> {
    let (transaction, rows) = query(transaction,
        "SELECT n.node_key FROM sqb_snapshot_nodes n JOIN sqb_current_snapshots c ON c.snapshot_id=n.snapshot_id \
         WHERE c.location_id=$1 AND c.target=$2",
        vec![Parameter::Id(location_id), Parameter::Text(target.into())]).await?;
    let mut nodes: BTreeSet<String> = BTreeSet::new();
    for row in &rows {
        nodes.insert(row["node_key"].as_str().unwrap_or_default().into());
    }
    let scope = PermissionScope {
        action: Action::View,
        location_id: Some(location_id),
        target: Some(target.into()),
        nodes,
    };
    let (transaction, context) =
        authorize_person(transaction, credentials, &scope, default_role).await?;
    Ok((transaction, context, scope.nodes))
}
