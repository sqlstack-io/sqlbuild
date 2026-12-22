//! The project's variables on a target's current publication: names for every reader, values for one with view.sql.

use uuid::Uuid;

use crate::declarations::main::definitions::frozen_definitions::frozen_definitions;
use crate::runs::_helpers::requests::selection_variables::selection_variables;
use crate::runs::main::listings::reads_variable_values::reads_variable_values;
use crate::snapshots::constants::VARIABLES_DOCUMENT;
use crate::snapshots::main::reads::read_current_record::read_current_record;
use crate::snapshots::main::reads::read_snapshot_documents::read_snapshot_documents;
use crate::snapshots::models::SelectionVariables;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::authorize_listed_nodes::authorize_listed_nodes;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// Every variable the project declares, the target or a job sets, or SQL reads, by name; empty before the first publication.
pub async fn read_selection_variables(
    store: &ControlStore,
    (context, principal): (&AuditContext, Uuid),
    (location_id, target): (Uuid, &str),
    default_role: DefaultRole,
) -> Result<SelectionVariables, ControlError> {
    let (transaction, _, current) = authorize_listed_nodes::<crate::authorization::models::Action>(
        begin(store, TransactionMode::Read).await?,
        (context, principal),
        (location_id, target),
        default_role,
    )
    .await?;
    let (transaction, snapshot) = read_current_record(transaction, (location_id, target)).await?;
    let Some(snapshot) = snapshot else {
        commit(transaction).await?;
        return Ok(SelectionVariables::default());
    };
    let (transaction, documents) = read_snapshot_documents(
        transaction,
        snapshot.snapshot_id,
        Some(&[VARIABLES_DOCUMENT]),
    )
    .await?;
    let (transaction, mut frozen) = frozen_definitions(transaction, [snapshot.snapshot_id]).await?;
    let definitions = frozen.take(snapshot.snapshot_id)?;
    let (transaction, values) =
        reads_variable_values(transaction, principal, (location_id, target, current)).await?;
    commit(transaction).await?;
    selection_variables(snapshot.snapshot_id, &documents, definitions, values)
}
