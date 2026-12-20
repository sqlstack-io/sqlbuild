//! Whether a person may assign roles server-wide; unaudited, for deciding what a read may name.

use crate::access::models::NoAmbientGrant;
use crate::access::types::AccessAction;
use std::collections::BTreeSet;

use uuid::Uuid;

use crate::access::main::decisions::allowed::allowed;
use crate::access::main::decisions::person_role_rows::person_role_rows;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Inside the caller's transaction, so the answer matches the rest of its read.
pub async fn person_assigns_roles<A: AccessAction>(
    transaction: ControlTransaction,
    principal_id: Uuid,
) -> Result<(ControlTransaction, bool), ControlError> {
    let (transaction, rows) = person_role_rows(transaction, principal_id, None).await?;
    let assigns = allowed(
        &rows.unwrap_or_default(),
        (None, None),
        &BTreeSet::new(),
        NoAmbientGrant,
    )
    .contains(&A::ROLE_ASSIGN);
    Ok((transaction, assigns))
}
