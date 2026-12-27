//! Report what a person may do without auditing; only display uses this, never a request's authorization.

use uuid::Uuid;

use crate::authorization::models::Action;
use crate::authorization::models::{LocationAccess, PersonAccess};
use crate::snapshots::main::reads::current_adapters::current_adapters;
use dagnet_server::access::main::read_person_access_in::read_person_access_in;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// `None` for a disabled or unknown person; locations without view on any node are left out.
pub(crate) async fn read_person_access(
    store: &ControlStore,
    principal_id: Uuid,
    default_role: DefaultRole,
) -> Result<Option<PersonAccess>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, grants) =
        read_person_access_in::<Action>(transaction, principal_id, default_role).await?;
    let Some(person) = grants else {
        commit(transaction).await?;
        return Ok(None);
    };
    let (transaction, adapters) = current_adapters(transaction).await?;
    commit(transaction).await?;
    Ok(Some(PersonAccess {
        principal_id,
        name: person.name,
        actions: person.actions,
        locations: person
            .locations
            .into_iter()
            .map(|current| LocationAccess {
                location_id: current.location_id,
                name: current.name,
                target: current.target,
                adapter: adapters.get(&current.snapshot_id).cloned(),
                actions: current.actions,
            })
            .collect(),
    }))
}
