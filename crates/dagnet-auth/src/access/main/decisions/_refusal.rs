//! Name granting roles without showing a location's custom roles to someone who cannot view it.

use crate::access::_helpers::coverage::granted_nodes;
use crate::access::_helpers::denials::denial_reason;
use crate::access::main::decisions::decide_grant::decide_grant;
use crate::access::models::{BuiltinRole, GrantDecision, PermissionScope};
use crate::access::types::{AccessAction, AmbientGrant};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;

/// Why `scope` was refused, naming its granting built-in roles and, to people who may list the location, covering custom roles.
pub(super) async fn refusal<A: AccessAction>(
    transaction: ControlTransaction,
    (rows, default_role): (&[Row], impl AmbientGrant<A>),
    scope: &PermissionScope<A>,
    missing: &[String],
) -> Result<(ControlTransaction, (String, String)), ControlError> {
    let mut roles: Vec<String> = [
        (BuiltinRole::Viewer, "viewer"),
        (BuiltinRole::Operator, "operator"),
        (BuiltinRole::Developer, "developer"),
        (BuiltinRole::Admin, "admin"),
    ]
    .into_iter()
    .filter(|(role, _)| A::builtin_allows(*role, scope.action))
    .map(|(_, name)| name.to_string())
    .collect();
    let mut transaction = transaction;
    if let (Some(location_id), Some(target)) = (scope.location_id, scope.target.clone()) {
        let nodes;
        (transaction, nodes) = query(
            transaction,
            "SELECT n.node_key FROM {prefix}snapshot_nodes n JOIN {prefix}current_snapshots c \
             ON c.snapshot_id=n.snapshot_id WHERE c.location_id=$1 AND c.target=$2",
            vec![Parameter::Id(location_id), Parameter::Text(target.clone())],
        )
        .await?;
        let location = PermissionScope {
            action: A::VIEW,
            location_id: Some(location_id),
            target: Some(target.clone()),
            nodes: nodes
                .iter()
                .map(|row| row["node_key"].as_str().unwrap_or_default().to_string())
                .collect(),
        };
        if matches!(
            decide_grant(rows, &location, default_role),
            GrantDecision::Granted(_)
        ) {
            let custom;
            (transaction, custom) = query(
                transaction,
                "SELECT role_key,resolved_grants_json FROM {prefix}effective_roles \
                 WHERE location_id=$1 AND target=$2 ORDER BY role_key",
                vec![Parameter::Id(location_id), Parameter::Text(target)],
            )
            .await?;
            for row in &custom {
                let nodes = granted_nodes(&row["resolved_grants_json"], scope.action);
                let covers = if missing.is_empty() {
                    !nodes.is_empty()
                } else {
                    missing.iter().any(|node| nodes.contains(node))
                };
                if covers {
                    roles.push(row["role_key"].as_str().unwrap_or_default().to_string());
                }
            }
        }
    }
    Ok((transaction, denial_reason(scope.action, missing, &roles)?))
}
