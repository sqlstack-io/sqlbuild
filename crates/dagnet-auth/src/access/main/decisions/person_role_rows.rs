//! The assigned and group roles of an active person, read in the caller's transaction.

use uuid::Uuid;

use crate::credentials::constants::ANONYMOUS_PRINCIPAL;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;

/// The assigned and group roles of an active person for `target`; `None` when the person is disabled or unknown, and none for the anonymous principal.
pub async fn person_role_rows(
    transaction: ControlTransaction,
    principal_id: Uuid,
    target: Option<String>,
) -> Result<(ControlTransaction, Option<Vec<Row>>), ControlError> {
    if principal_id == ANONYMOUS_PRINCIPAL {
        return Ok((transaction, Some(Vec::new())));
    }
    let (transaction, people) = query(
        transaction,
        "SELECT principal_id FROM {prefix}principals WHERE principal_id=$1 AND disabled_at IS NULL",
        vec![Parameter::Id(principal_id)],
    )
    .await?;
    if people.is_empty() {
        return Ok((transaction, None));
    }
    let (transaction, rows) = query(transaction,
        "SELECT r.role_key,r.location_id,r.target,r.group_name,e.resolved_grants_json FROM \
         (SELECT role_key,location_id,target,NULL AS group_name FROM {prefix}role_assignments WHERE principal_id=$1 \
          UNION ALL SELECT g.role_key,g.location_id,g.target,g.group_name FROM {prefix}person_groups p \
          JOIN {prefix}group_roles g ON g.group_name=p.group_name WHERE p.principal_id=$1) r \
         LEFT JOIN {prefix}effective_roles e ON e.location_id=r.location_id AND e.role_key=r.role_key AND e.target=$2 \
         ORDER BY r.role_key,r.group_name",
        vec![Parameter::Id(principal_id), Parameter::OptionalText(target)]).await?;
    Ok((transaction, Some(rows)))
}
