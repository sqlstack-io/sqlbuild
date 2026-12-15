//! A variable shows its name to every reader and its value only to one who holds view.sql on every current node of the target; stored runs keep the values.

use uuid::Uuid;

use crate::credentials::models::Action;
use crate::snapshots::main::write_sets::holds_on_current_nodes::holds_on_current_nodes;
use crate::store::errors::ControlError;
use crate::store::models::ControlTransaction;

/// Whether the person may read variable values on the target: view.sql on every node of its current snapshot, decided without recording a denial.
pub(crate) async fn reads_variable_values(
    transaction: ControlTransaction,
    principal_id: Uuid,
    (location_id, target): (Uuid, &str),
) -> Result<(ControlTransaction, bool), ControlError> {
    holds_on_current_nodes(
        transaction,
        principal_id,
        (Action::ViewSql, location_id, target),
    )
    .await
}
