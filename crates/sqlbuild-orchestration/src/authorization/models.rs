//! What a person may do, reported for the UI to show or hide actions; every request is still authorized.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::authorization::types::RoleGrant;
use dagnet_auth::access::models::BuiltinRole;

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
    /// Run a model's query read-only and read its first rows, which spends warehouse time.
    #[serde(rename = "data.preview")]
    DataPreview,
    #[serde(rename = "user.manage")]
    UserManage,
    #[serde(rename = "role.assign")]
    RoleAssign,
    #[serde(rename = "audit.view")]
    AuditView,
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
