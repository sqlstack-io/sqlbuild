//! Report what a person may do without auditing; only display uses this, never a request's authorization.

use std::collections::BTreeSet;

use uuid::Uuid;

use crate::authorization::models::Action;
use crate::authorization::models::{LocationAccess, PersonAccess};
use crate::snapshots::main::reads::current_targets::current_targets;
use crate::snapshots::main::reads::read_snapshot_keys::read_snapshot_keys;
use dagnet_auth::access::main::decisions::allowed::allowed;
use dagnet_auth::access::main::decisions::person_role_rows::person_role_rows;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

/// `None` for a disabled or unknown person; locations without view on any node are left out.
pub(crate) async fn read_person_access(
    store: &ControlStore,
    principal_id: Uuid,
    default_role: DefaultRole,
) -> Result<Option<PersonAccess>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, people) = query(
        transaction,
        "SELECT name FROM sqb_principals WHERE principal_id=$1 AND disabled_at IS NULL",
        vec![Parameter::Id(principal_id)],
    )
    .await?;
    let Some(name) = people
        .first()
        .map(|row| row["name"].as_str().unwrap_or_default().to_owned())
    else {
        commit(transaction).await?;
        return Ok(None);
    };
    let (transaction, rows) = person_role_rows(transaction, principal_id, None).await?;
    let actions = allowed(
        &rows.unwrap_or_default(),
        (None, None),
        &BTreeSet::new(),
        DefaultRole::None,
    );
    let (mut transaction, targets) = current_targets(transaction).await?;
    let mut locations: Vec<LocationAccess> = Vec::new();
    for current in targets {
        let (next, nodes) = read_snapshot_keys(transaction, current.snapshot_id).await?;
        let (next, rows) =
            person_role_rows(next, principal_id, Some(current.target.clone())).await?;
        transaction = next;
        let actions = allowed(
            &rows.unwrap_or_default(),
            (Some(current.location_id), Some(current.target.clone())),
            &nodes,
            default_role,
        );
        if actions.contains(&Action::View) {
            locations.push(LocationAccess {
                location_id: current.location_id,
                name: current.name,
                target: current.target,
                adapter: current.adapter,
                actions,
            });
        }
    }
    commit(transaction).await?;
    Ok(Some(PersonAccess {
        principal_id,
        name,
        actions,
        locations,
    }))
}
