//! A variable shows its name to every reader and its value only to one who holds view.sql on every current node of the target; stored runs keep the values.

use std::collections::BTreeSet;

use uuid::Uuid;

use crate::authorization::models::Action;
use crate::snapshots::main::write_sets::holds_on_nodes::holds_on_nodes;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Whether the person may read variable values on the target: view.sql on every one of `nodes`, the current snapshot's that the read's own view check covered, decided without recording a denial.
pub(crate) async fn reads_variable_values(
    transaction: ControlTransaction,
    principal_id: Uuid,
    (location_id, target, nodes): (Uuid, &str, BTreeSet<String>),
) -> Result<(ControlTransaction, bool), ControlError> {
    holds_on_nodes(
        transaction,
        principal_id,
        (Action::ViewSql, location_id, target),
        nodes,
    )
    .await
}
