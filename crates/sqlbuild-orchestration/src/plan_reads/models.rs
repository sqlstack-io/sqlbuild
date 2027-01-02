//! What the Plan page reads from a location's plan: its sections a page at a time, a model's diff, the summary and its timings.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::platform::models::LocationWorkOutcome;
use dagnet_server::platform::models::WorkProgress;

/// A plan section, read a page at a time beside its summary, in the order the plan reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PlanRowSection {
    /// Models that couldn't be planned, with their errors.
    PlanningError,
    /// Models an explicit cursor window skips, as it ends before their `cursor_start`.
    WindowBeforeCursorStart,
    /// Built models the plan rebuilds in full.
    FullRefresh,
    QueryChanged,
    FunctionChanged,
    ConfigChanged,
    SchemaChanged,
    /// Built models with no recorded build.
    FirstRun,
    Renamed,
    /// Built models with no change of their own.
    RoutineModels,
    Migrations,
    ColumnMigrations,
    TableTypeConversions,
    Retention,
    LoaderReloads,
    LoaderLoads,
    SourceReloads,
    SourceLoads,
    /// YAML `load:` entries the run reloads.
    LoadReloads,
    /// YAML `load:` entries the run loads.
    Loads,
    /// Functions whose definition changed.
    ChangedFunctions,
    /// Functions without a change.
    Functions,
    /// Seeds the run loads for the first time.
    FirstRunSeeds,
    /// Seeds whose definition or settings changed.
    ChangedSeeds,
    /// Seeds the run loads or reports on without a change of their own.
    UnchangedSeeds,
    PythonNodes,
    /// `--changed` nodes held back for a job's own run.
    HeldBack,
    /// `--changed` nodes that run only when something they read changed.
    Unchanged,
    /// Plan warnings of `warning` or `error` severity.
    Warnings,
    /// Plan warnings of `info` severity, which inform rather than warn.
    Notes,
}

/// One page of a section's rows whose name contains `name`, ignoring case; `offset` defaults to 0 and `limit` to the cap.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanRowsQuery {
    pub section: PlanRowSection,
    pub offset: Option<usize>,
    pub limit: Option<usize>,
    pub name: Option<String>,
    /// The member of a group plan to page; required for a group plan, refused for any other.
    pub member: Option<String>,
}

/// A page of a plan section with the `--changed` runs, warnings and cursor window starts of its models.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanRows {
    /// Rows matching the name filter; the section's size without one.
    pub total: usize,
    /// Rows in the section, filter or not.
    pub section_total: usize,
    /// Model rows carry `diff_stats` in place of their diff text, which `plans/{request_id}/diff` serves.
    #[schema(value_type = Vec<Object>)]
    pub rows: Vec<serde_json::Value>,
    #[schema(value_type = Vec<Object>)]
    pub runs: Vec<serde_json::Value>,
    #[schema(value_type = Vec<Object>)]
    pub warnings: Vec<serde_json::Value>,
    pub cursor_window_starts: std::collections::BTreeMap<String, String>,
}

/// One planned model's diff text, as `sqb plan` prints it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanModelDiff {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query_diff: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_diff: Option<Vec<String>>,
}

/// The model whose diff to read.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanDiffQuery {
    pub model: String,
    /// The member of a group plan the model was planned in; required for a group plan, refused for any other.
    pub member: Option<String>,
}

/// A planned model's diff text, stored beside its plan document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanDiffRead {
    pub model: String,
    #[serde(flatten)]
    pub diff: PlanModelDiff,
}

/// A plan request's state with its summary: changed models in full, large sections as counts to page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanSummaryRead {
    pub expires_at: DateTime<Utc>,
    /// `None` until the location answers; a plan's document is its summary.
    pub outcome: Option<LocationWorkOutcome>,
    /// How long the location took to plan, step by step; `None` until it planned, or when planning failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timings: Option<PlanTimings>,
    /// While the plan waits: the step its location last reported and how long ago it was asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<WorkProgress>,
    /// Seconds from asking for the plan to its answer, the whole of a job group's plan included; `None` until answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered_seconds: Option<f64>,
}

/// How long one plan took: its steps in pipeline order with `Other` last, and what it read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanTimings {
    pub total_seconds: f64,
    pub steps: Vec<PlanTimingStep>,
    /// `synced_state` for a preview over the synced warehouse state; `live` when it read the warehouse.
    pub planned_from: String,
    /// When the plan the location kept, and answered with again, was made; `None` for a new plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reused_from: Option<DateTime<Utc>>,
    /// How often each compile and planning stage ran for this plan, by stage; empty when none ran.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub work: BTreeMap<String, u64>,
}

/// One planning step and its wall time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanTimingStep {
    pub name: String,
    pub seconds: f64,
}
