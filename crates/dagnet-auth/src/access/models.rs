//! Built-in roles, a request's permission scope, custom-role grants and the decision over them.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BuiltinRole {
    Viewer,
    Operator,
    Developer,
    Admin,
}

/// One grant of a project role: node selectors, their permissions, and each selector's nodes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "A: Deserialize<'de> + Ord"))]
pub struct RoleGrant<A> {
    pub nodes: std::collections::BTreeSet<String>,
    pub permissions: std::collections::BTreeSet<A>,
    #[serde(default)]
    pub resolved_nodes: std::collections::BTreeMap<String, std::collections::BTreeSet<String>>,
}

/// Scope is computed by the server from the operation, never accepted as a claimed write set.
#[derive(Clone, Debug, Serialize)]
pub struct PermissionScope<A> {
    pub action: A,
    pub location_id: Option<Uuid>,
    pub target: Option<String>,
    pub nodes: std::collections::BTreeSet<String>,
}

impl<A> PermissionScope<A> {
    /// An action on every node, installation-wide or within one location target.
    pub fn action(action: A, target: Option<(Uuid, &str)>) -> Self {
        Self {
            action,
            location_id: target.map(|(location_id, _)| location_id),
            target: target.map(|(_, target)| target.into()),
            nodes: Default::default(),
        }
    }
}

/// How a scope is decided: the granting role label, or the nodes no role covers.
pub enum GrantDecision {
    Granted(String),
    Denied(Vec<String>),
}

/// A built-in role by name, or a custom role a location publishes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(untagged)]
pub enum RoleKey {
    Builtin(BuiltinRole),
    Custom(String),
}

impl From<BuiltinRole> for RoleKey {
    fn from(role: BuiltinRole) -> Self {
        Self::Builtin(role)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RoleAssignmentRequest {
    pub principal_id: Uuid,
    pub role: RoleKey,
    pub location_id: Option<Uuid>,
    pub target: Option<String>,
    #[serde(default)]
    pub revoke: bool,
}

/// Administrator membership and person eligibility share the final-admin invariant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AdministratorChange {
    Grant,
    Revoke,
    Disable,
    Enable,
}

/// A request that holds nothing without a grant, as every administration request does.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoAmbientGrant;

impl<A> crate::access::types::AmbientGrant<A> for NoAmbientGrant {
    fn ambient_grant(&self, _action: A) -> Option<String> {
        None
    }
}
