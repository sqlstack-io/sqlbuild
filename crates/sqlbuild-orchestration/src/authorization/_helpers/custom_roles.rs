//! Published project roles take effect at once; their node coverage follows each snapshot.

use crate::snapshots::main::reads::read_snapshot_documents::read_snapshot_documents;
use std::collections::BTreeMap;

use dagnet_core::digest::main::sha256_hex::sha256_hex;
use serde_json::Value;
use uuid::Uuid;

use crate::authorization::models::{Action, RoleDefinition};
use crate::authorization::types::RoleGrant;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

const ADMINISTRATIVE: [Action; 3] = [Action::UserManage, Action::RoleAssign, Action::AuditView];

const BUILTIN: [&str; 4] = ["viewer", "operator", "developer", "admin"];

fn valid_grant(grant: &RoleGrant) -> bool {
    let blank_selector = grant
        .nodes
        .iter()
        .any(|selector| selector.trim().is_empty());
    let administrative = grant
        .permissions
        .iter()
        .any(|action| ADMINISTRATIVE.contains(action));
    !grant.nodes.is_empty() && !blank_selector && !grant.permissions.is_empty() && !administrative
}

/// Each published role's description by key; the document was validated when it was published.
fn decode_roles_descriptions(
    document: Option<&Value>,
) -> Result<BTreeMap<String, String>, ControlError> {
    let roles: BTreeMap<String, RoleDefinition> = document.map_or_else(
        || Ok(BTreeMap::new()),
        |document| {
            serde_json::from_value(document.clone())
                .map_err(|error| ControlError::Invalid(format!("roles: {error}")))
        },
    )?;
    Ok(roles
        .into_iter()
        .map(|(key, role)| (key, role.description))
        .collect())
}

pub(crate) fn decode_roles(
    document: Option<&Value>,
) -> Result<BTreeMap<String, Vec<RoleGrant>>, ControlError> {
    let roles: BTreeMap<String, RoleDefinition> = document.map_or_else(
        || Ok(BTreeMap::new()),
        |document| {
            serde_json::from_value(document.clone())
                .map_err(|error| ControlError::Invalid(format!("roles: {error}")))
        },
    )?;
    let mut published: BTreeMap<String, Vec<RoleGrant>> = BTreeMap::new();
    for (key, definition) in roles {
        if key.trim().is_empty()
            || BUILTIN.contains(&key.to_lowercase().as_str())
            || definition.description.trim().is_empty()
            || definition.grants.is_empty()
            || !definition.grants.iter().all(valid_grant)
        {
            return Err(ControlError::Invalid(format!(
                "role {key} needs a description, a key that is not a built-in role, and grants of node selectors with only non-administrative permissions"
            )));
        }
        let mut grants: Vec<RoleGrant> = definition.grants;
        grants.sort();
        grants.dedup();
        published.insert(key, grants);
    }
    Ok(published)
}

fn grants_digest(grants: Option<&[RoleGrant]>) -> Result<Option<String>, ControlError> {
    let Some(grants) = grants else {
        return Ok(None);
    };
    let text =
        serde_json::to_string(grants).map_err(|error| ControlError::Invalid(error.to_string()))?;
    Ok(Some(sha256_hex(text.as_bytes())))
}

/// Append a role's coverage change to the snapshot's change feed, after its node changes.
pub(crate) async fn record_role_change(
    transaction: ControlTransaction,
    (snapshot_id, role_key): (Uuid, &str),
    (before, after): (Option<&[RoleGrant]>, Option<&[RoleGrant]>),
) -> Result<ControlTransaction, ControlError> {
    let kind = match (before, after) {
        (None, _) => "added",
        (Some(_), Some(_)) => "changed",
        (Some(_), None) => "removed",
    };
    let (transaction, rows) = query(
        transaction,
        "SELECT COALESCE(MAX(change_seq) + 1, 0) AS next FROM sqb_snapshot_changes WHERE snapshot_id=$1",
        vec![Parameter::Id(snapshot_id)],
    )
    .await?;
    let sequence = rows
        .first()
        .and_then(|row| row["next"].as_i64())
        .unwrap_or_default();
    let (transaction, _) = query(transaction,
        "INSERT INTO sqb_snapshot_changes (snapshot_id, change_seq, change_kind, subject_key, before_hash, after_hash) \
         VALUES ($1,$2,$3,$4,$5,$6)",
        vec![Parameter::Id(snapshot_id), Parameter::Integer(sequence), Parameter::Text(kind.into()),
            Parameter::Text(format!("role:{role_key}")), Parameter::OptionalText(grants_digest(before)?),
            Parameter::OptionalText(grants_digest(after)?)]).await?;
    Ok(transaction)
}
impl dagnet_server::access::types::RoleDescriptions for Action {
    async fn descriptions(
        transaction: ControlTransaction,
        snapshot_id: Uuid,
    ) -> Result<
        (
            ControlTransaction,
            std::collections::BTreeMap<String, String>,
        ),
        ControlError,
    > {
        let (transaction, documents) =
            read_snapshot_documents(transaction, snapshot_id, Some(&["roles"])).await?;
        Ok((
            transaction,
            decode_roles_descriptions(documents.get("roles"))?,
        ))
    }
}
