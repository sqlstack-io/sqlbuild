//! Built-in roles, a request's permission scope, custom-role grants and the decision over them.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::credentials::models::{ServiceKey, ServiceKeyOrigin};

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

/// One working key of a service account; never the key itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ServiceKeySummary {
    pub key_id: Uuid,
    /// The non-secret start of the key, e.g. `sqbk_Q7m2xT`.
    pub prefix: String,
    pub origin: ServiceKeyOrigin,
    pub created_at: DateTime<Utc>,
    /// Who made it; none when the control-store owner did, with the CLI.
    pub created_by: Option<String>,
    /// The last request this key authenticated that wasn't refused.
    pub last_used_at: Option<DateTime<Utc>>,
    /// When a key replaced by a rotation stops working; none for the current key.
    pub expires_at: Option<DateTime<Utc>>,
}

/// A service account as administrators see it: its role, state and working keys.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ServiceAccountSummary {
    pub principal_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    /// Its built-in role everywhere; none when it holds no installation-wide built-in role.
    pub role: Option<BuiltinRole>,
    pub created_at: DateTime<Utc>,
    pub created_by: Option<String>,
    /// While set, every key of the account is refused.
    pub disabled_at: Option<DateTime<Utc>>,
    /// The newest last use of any of its keys, stopped ones included.
    pub last_used_at: Option<DateTime<Utc>>,
    /// Keys that work, or will once the account is enabled: the current key first, then one still in its overlap.
    pub keys: Vec<ServiceKeySummary>,
}

/// A service account with a key that is returned only this once; the store keeps only its hash.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct IssuedServiceKey {
    pub account: ServiceAccountSummary,
    #[schema(value_type = String)]
    pub key: ServiceKey,
}

/// A service account to add: its name, what uses it, and its built-in role everywhere.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewServiceAccount {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    pub role: BuiltinRole,
}

/// A rotation: how many minutes the replaced key keeps working, at most a day; none or 0 stops it at once.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ServiceKeyRotation {
    #[serde(default)]
    pub overlap_minutes: Option<i64>,
}

/// Who changes a service account: an authenticated person, whose permissions are checked, or the control-store owner.
#[derive(Clone, Copy, Debug)]
pub enum ServiceAccountAuthority {
    Owner,
    Person(Uuid),
}

/// A person as administrators see them: how they sign in, their SSO groups and live sessions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PersonSummary {
    pub principal_id: Uuid,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub disabled_at: Option<DateTime<Utc>>,
    pub has_password: bool,
    /// Groups the identity provider reported at the person's last SSO sign-in.
    pub groups: Vec<String>,
    /// Unrevoked, unexpired browser and CLI sessions; none while the person is disabled.
    pub active_sessions: i64,
    pub last_signed_in_at: Option<DateTime<Utc>>,
}

/// Who holds which role where: assigned to people here, or mapped to SSO groups in server config.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RoleHoldings {
    pub assignments: Vec<PersonRole>,
    pub group_roles: Vec<GroupRole>,
}

/// A role assigned to one person, everywhere or on one location and target.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PersonRole {
    pub assignment_id: Uuid,
    pub principal_id: Uuid,
    pub name: String,
    pub role_key: String,
    pub location_id: Option<Uuid>,
    pub target: Option<String>,
}

/// A role every member of an SSO group holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct GroupRole {
    pub group_name: String,
    pub role_key: String,
    pub location_id: Option<Uuid>,
    pub target: Option<String>,
}

/// What a trusted proxy's username resolves to; a concurrent first sign-in resolves to the same person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProxyPerson {
    Person(uuid::Uuid),
    /// Unknown with provisioning off, bound to a missing person, or disabled.
    Refused,
    /// Unknown, and its name already belongs to another principal, which is not taken over.
    NameTaken,
}
