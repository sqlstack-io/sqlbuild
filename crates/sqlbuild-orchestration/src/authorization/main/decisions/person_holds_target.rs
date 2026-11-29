//! Whether a person holds an action on every node of a target, unaudited: change notices recheck view before every notice, and reads trim detail with it.

use uuid::Uuid;

use crate::authorization::main::decisions::holds_target_in::holds_target_in;
use crate::credentials::models::{Action, DefaultRole};
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit};
use crate::store::models::{ControlStore, TransactionMode};

/// Whether an active person holds `action` on every current node of the target; with view, as listings require.
pub(crate) async fn person_holds_target(
    store: &ControlStore,
    principal_id: Uuid,
    scope: (Action, Uuid, &str),
    default_role: DefaultRole,
) -> Result<bool, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, holds) =
        holds_target_in(transaction, principal_id, scope, default_role).await?;
    commit(transaction).await?;
    Ok(holds)
}
