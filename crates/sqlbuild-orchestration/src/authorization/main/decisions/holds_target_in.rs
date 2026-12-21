//! Whether a person holds an action on every node of a target, inside a read that decides what to show by it.

use uuid::Uuid;

use crate::authorization::models::Action;
use crate::authorization::types::PermissionScope;
use crate::snapshots::main::reads::read_snapshot_keys::read_snapshot_keys;
use dagnet_auth::access::main::decisions::decide_grant::decide_grant;
use dagnet_auth::access::main::decisions::person_role_rows::person_role_rows;
use dagnet_auth::access::models::GrantDecision;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Whether an active person holds `action` on every current node of the target, in the caller's transaction.
pub(crate) async fn holds_target_in(
    transaction: ControlTransaction,
    principal_id: Uuid,
    (action, location_id, target): (Action, Uuid, &str),
    default_role: DefaultRole,
) -> Result<(ControlTransaction, bool), ControlError> {
    let (transaction, current) = query(
        transaction,
        "SELECT c.snapshot_id FROM sqb_current_snapshots c JOIN sqb_locations l \
         ON l.location_id=c.location_id WHERE l.archived_at IS NULL AND c.location_id=$1 AND c.target=$2",
        vec![Parameter::Id(location_id), Parameter::Text(target.into())],
    )
    .await?;
    let Some(snapshot_id) = current.first() else {
        return Ok((transaction, false));
    };
    let (transaction, nodes) = read_snapshot_keys(
        transaction,
        serde_json::from_value(snapshot_id["snapshot_id"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?,
    )
    .await?;
    let (transaction, rows) =
        person_role_rows(transaction, principal_id, Some(target.into())).await?;
    let Some(rows) = rows else {
        return Ok((transaction, false));
    };
    let scope = PermissionScope {
        action,
        location_id: Some(location_id),
        target: Some(target.into()),
        nodes,
    };
    let holds = matches!(
        decide_grant(&rows, &scope, default_role),
        GrantDecision::Granted(_)
    );
    Ok((transaction, holds))
}
