//! What a person may do, reported for the UI to show or hide actions; every request is still authorized.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::credentials::models::ServiceKeyOrigin;

/// One location target the person can view, with the actions allowed on at least one of its nodes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct LocationAccess {
    pub location_id: Uuid,
    pub name: String,
    pub target: String,
    /// The target's adapter, such as `snowflake` or `duckdb`, from its current publication; null when it published no connection.
    pub adapter: Option<String>,
    pub actions: Vec<Action>,
}

/// What a trusted proxy's username resolves to; a concurrent first sign-in resolves to the same person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProxyPerson {
    Person(uuid::Uuid),
    /// Unknown with provisioning off, bound to a missing person, or disabled.
    Refused,
    /// Unknown, and its name already belongs to another principal, which is not taken over.
    NameTaken,
}

/// The person's name, the actions allowed server-wide, and the location targets they can view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct PersonAccess {
    pub principal_id: Uuid,
    pub name: String,
    pub actions: Vec<Action>,
    pub locations: Vec<LocationAccess>,
}

/// What a target's role overview is built from, read in one transaction.
#[derive(Debug)]
pub(crate) struct RoleFacts {
    pub(crate) custom: Vec<dagnet_store::store::types::Row>,
    pub(crate) holders: std::collections::BTreeMap<String, u64>,
    pub(crate) descriptions: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, serde::Deserialize)]
pub(crate) struct RoleHolderCount {
    pub(crate) role_key: String,
    pub(crate) holders: u64,
}

#[derive(Debug, serde::Deserialize)]
pub(crate) struct CurrentSnapshotId {
    pub(crate) snapshot_id: Uuid,
}

/// A row whose location and target decide whether a person's target-scoped read may name it.
#[derive(Clone, Copy, Debug)]
pub(crate) enum TargetRow {
    Run(Uuid),
    Trigger(Uuid),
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

/// A role usable on one location target: built in, or published by the location's project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RoleOverview {
    pub key: String,
    pub builtin: bool,
    /// The project's description; absent for built-in roles.
    pub description: Option<String>,
    /// Built-in roles: one grant without selectors, meaning every node. Custom roles: their published grants.
    pub grants: Vec<RoleOverviewGrant>,
    /// Active people holding the role here or everywhere, assigned directly or through an SSO group.
    pub holders: u64,
}

/// Node selectors, the actions they grant, and the nodes each selector matched when published.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RoleOverviewGrant {
    pub nodes: Vec<String>,
    pub permissions: Vec<Action>,
    pub matched: std::collections::BTreeMap<String, Vec<String>>,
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

/// Closed permission vocabulary; unknown actions fail deserialization.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, utoipa::ToSchema,
)]
pub enum Action {
    #[serde(rename = "view")]
    View,
    #[serde(rename = "view.sql")]
    ViewSql,
    #[serde(rename = "view.evidence")]
    ViewEvidence,
    #[serde(rename = "job.run")]
    JobRun,
    #[serde(rename = "run.cancel")]
    RunCancel,
    #[serde(rename = "run.rerun")]
    RunRerun,
    #[serde(rename = "run.rewrite_history")]
    RunRewriteHistory,
    #[serde(rename = "run.prioritise")]
    RunPrioritise,
    #[serde(rename = "run.warehouse")]
    RunWarehouse,
    #[serde(rename = "run.vars")]
    RunVars,
    #[serde(rename = "run.load")]
    RunLoad,
    #[serde(rename = "run.clone")]
    RunClone,
    #[serde(rename = "run.janitor")]
    RunJanitor,
    #[serde(rename = "trigger.toggle")]
    TriggerToggle,
    #[serde(rename = "sensor.reset_cursor")]
    SensorResetCursor,
    #[serde(rename = "run.adhoc")]
    RunAdhoc,
    #[serde(rename = "connection.test")]
    ConnectionTest,
    #[serde(rename = "location.republish")]
    LocationRepublish,
    #[serde(rename = "user.manage")]
    UserManage,
    #[serde(rename = "role.assign")]
    RoleAssign,
    #[serde(rename = "audit.view")]
    AuditView,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BuiltinRole {
    Viewer,
    Operator,
    Developer,
    Admin,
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

/// One grant of a project role: node selectors, their permissions, and each selector's nodes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleGrant {
    pub nodes: std::collections::BTreeSet<String>,
    pub permissions: std::collections::BTreeSet<Action>,
    #[serde(default)]
    pub resolved_nodes: std::collections::BTreeMap<String, std::collections::BTreeSet<String>>,
}

/// One project role of a `roles.toml` file or a published `roles` document.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleDefinition {
    pub description: String,
    pub grants: Vec<RoleGrant>,
}

/// The reviewed project-root `roles.toml` file.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RolesFile {
    #[serde(default)]
    pub(crate) roles: std::collections::BTreeMap<String, RoleDefinition>,
}

/// Installation-owned ambient access; never permits an administrative or execution default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DefaultRole {
    #[default]
    None,
    Viewer,
    /// A request without credentials that `[server.anonymous_run_reads]` let through: view, and view.evidence when `evidence`. Only the server's configuration grants it.
    #[serde(skip)]
    AnonymousRunReader {
        evidence: bool,
    },
}

/// Scope is computed by the server from the operation, never accepted as a claimed write set.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct PermissionScope {
    pub(crate) action: Action,
    pub(crate) location_id: Option<Uuid>,
    pub(crate) target: Option<String>,
    pub(crate) nodes: std::collections::BTreeSet<String>,
}

impl PermissionScope {
    /// An action on every node, installation-wide or within one location target.
    pub(crate) fn action(action: Action, target: Option<(Uuid, &str)>) -> Self {
        Self {
            action,
            location_id: target.map(|(location_id, _)| location_id),
            target: target.map(|(_, target)| target.into()),
            nodes: Default::default(),
        }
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
#[derive(Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct IssuedServiceKey {
    pub account: ServiceAccountSummary,
    pub key: String,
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

#[derive(Clone, Copy, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ServiceAccountState {
    pub disabled: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ServiceAccountRole {
    pub role: BuiltinRole,
}

/// Who changes a service account: an authenticated person, whose permissions are checked, or the control-store owner.
#[derive(Clone, Copy, Debug)]
pub enum ServiceAccountAuthority {
    Owner,
    Person(Uuid),
}

/// Never prints the key, so a debug log can't leak it.
impl std::fmt::Debug for IssuedServiceKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("IssuedServiceKey")
            .field("account", &self.account)
            .field("key", &"[redacted]")
            .finish()
    }
}
