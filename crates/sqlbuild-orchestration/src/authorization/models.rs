//! What a person may do, reported for the UI to show or hide actions; every request is still authorized.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::authorization::types::RoleGrant;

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

/// A row whose location and target decide whether a person's target-scoped read may name it.
#[derive(Clone, Copy, Debug)]
pub(crate) enum TargetRow {
    Run(Uuid),
    Trigger(Uuid),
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
