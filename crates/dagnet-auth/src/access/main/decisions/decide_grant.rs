//! The side-effect-free decision every person check shares.

use serde_json::json;

use crate::access::_helpers::coverage::custom_coverage;
use crate::access::models::{BuiltinRole, GrantDecision, PermissionScope};
use crate::access::types::{AccessAction, AmbientGrant};
use dagnet_store::store::types::Row;

/// Decide `scope` from role rows loaded for its target: a built-in role, then custom coverage, then the default role.
pub fn decide_grant<A: AccessAction>(
    rows: &[Row],
    scope: &PermissionScope<A>,
    default_role: impl AmbientGrant<A>,
) -> GrantDecision {
    let rows: Vec<&Row> = rows
        .iter()
        .filter(|row| {
            (row["location_id"].is_null() || row["location_id"] == json!(scope.location_id))
                && (row["target"].is_null() || row["target"] == json!(scope.target))
        })
        .collect();
    let builtin = rows.iter().find(|row| {
        serde_json::from_value::<BuiltinRole>(row["role_key"].clone())
            .is_ok_and(|role| A::builtin_allows(role, scope.action))
    });
    if let Some(row) = builtin {
        let role = row["role_key"].as_str().unwrap_or_default();
        return GrantDecision::Granted(match row["group_name"].as_str() {
            Some(group) => format!("group:{group}:{role}"),
            None => role.into(),
        });
    }
    let (granting, missing) = custom_coverage(&rows, scope);
    if !granting.is_empty() && missing.is_empty() {
        return GrantDecision::Granted(granting.join("+"));
    }
    if let Some(role) = default_role.ambient_grant(scope.action) {
        return GrantDecision::Granted(role);
    }
    GrantDecision::Denied(missing)
}
