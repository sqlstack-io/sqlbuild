//! Check results, their SQL and evidence, a run's warehouse statements, and maintenance history as people read them.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::warehouse_metadata::models::{
    WarehouseAuditRecord, WarehouseJanitorRecord, WarehouseMigrationRecord,
};

/// One stored check result. Its SQL, error texts and evidence rows need their own permissions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CheckResult {
    pub event_id: Uuid,
    /// Identity of the check; a renamed model or changed severity or thresholds starts a new one.
    pub binding_key: String,
    pub audit_name: String,
    pub audit_definition_name: String,
    pub audit_description: Option<String>,
    pub attachment_kind: String,
    pub attached_target_kind: Option<String>,
    pub attached_target_name: Option<String>,
    pub attached_column_name: Option<String>,
    pub severity: String,
    pub evaluation_mode: String,
    pub run_scope_phase: String,
    pub thresholds_json: Option<String>,
    pub occurred_at: DateTime<Utc>,
    pub run_id: String,
    pub invocation_id: String,
    pub outcome: String,
    pub violation_count: Option<i64>,
    pub measured_value: Option<String>,
    pub sample_count: Option<i64>,
    pub sample_unit: Option<String>,
    pub minimum_samples: Option<i64>,
    pub evidence_count: Option<i64>,
    pub evidence_truncated: Option<String>,
    pub reused: String,
    /// An error-severity failure its build let through instead of holding anything back.
    #[serde(default)]
    pub ignored: bool,
    /// The check list's outcomes of the check's newest results, oldest first, ending with this one; absent from a check's history.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recent_outcomes: Option<Vec<String>>,
}

impl CheckResult {
    pub(crate) fn new(event_id: Uuid, record: WarehouseAuditRecord, ignored: bool) -> Self {
        Self {
            event_id,
            binding_key: record.binding_key,
            audit_name: record.audit_name,
            audit_definition_name: record.audit_definition_name,
            audit_description: record.audit_description,
            attachment_kind: record.attachment_kind,
            attached_target_kind: record.attached_target_kind,
            attached_target_name: record.attached_target_name,
            attached_column_name: record.attached_column_name,
            severity: record.severity,
            evaluation_mode: record.evaluation_mode,
            run_scope_phase: record.run_scope_phase,
            thresholds_json: record.thresholds_json,
            occurred_at: record.occurred_at,
            run_id: record.run_id,
            invocation_id: record.invocation_id,
            outcome: record.outcome,
            violation_count: record.violation_count,
            measured_value: record.measured_value,
            sample_count: record.sample_count,
            sample_unit: record.sample_unit,
            minimum_samples: record.minimum_samples,
            evidence_count: record.evidence_count,
            evidence_truncated: record.evidence_truncated,
            reused: record.reused,
            ignored,
            recent_outcomes: None,
        }
    }
}

/// A check's latest SQL and error texts, which quote SQL; `view.sql` reads them, audited.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CheckSql {
    pub event_id: Uuid,
    pub binding_key: String,
    pub executed_sql: Option<String>,
    pub measurement_sql: Option<String>,
    pub evidence_sql: Option<String>,
    pub execution_error: Option<String>,
    pub evidence_error: Option<String>,
}

/// One result's stored evidence rows; `view.evidence` reads them, audited.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CheckEvidence {
    pub event_id: Uuid,
    pub binding_key: String,
    /// Every row key, in sorted order; the warehouse stores rows with sorted keys.
    pub columns: Vec<String>,
    /// Scalar cells aligned to `columns`; a row without a key holds null there.
    #[schema(value_type = Vec<Vec<Object>>)]
    pub rows: Vec<Vec<serde_json::Value>>,
    pub truncated: Option<String>,
    /// The warehouse's error, SQLSTATE included, when the audit's query could not run; redacted like a node's.
    pub execution_error: Option<String>,
}

/// One old-name view step as people read it: copied grants are counted, never returned as statements.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct MaintenanceOldNameView {
    pub state_database: Option<String>,
    pub state_schema: String,
    pub event_id: String,
    pub target_name: Option<String>,
    pub event_type: String,
    pub migration_event_id: String,
    pub destination_model: String,
    pub old_database: Option<String>,
    pub old_schema: Option<String>,
    pub old_name: String,
    pub new_database: Option<String>,
    pub new_schema: String,
    pub new_name: String,
    pub view_retention: Option<String>,
    pub archive_name: Option<String>,
    pub column_aliases: Option<String>,
    /// How many grants were copied onto the view; null until it exists or when the stored list is unreadable.
    pub grants_copied: Option<u64>,
    pub view_sql: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
    pub drop_reason: Option<String>,
    pub run_id: String,
    pub created_at: DateTime<Utc>,
}

/// Recorded moves, their old-name view steps and janitor cleanups, newest moves first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct MaintenanceHistory {
    pub migrations: Vec<WarehouseMigrationRecord>,
    /// Every step recorded for the listed moves, oldest first; same-time steps are not in step order.
    pub old_name_views: Vec<MaintenanceOldNameView>,
    /// Empty when the history is for one model; cleanups are not tied to models.
    pub janitor_events: Vec<WarehouseJanitorRecord>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaintenanceQuery {
    pub node: Option<String>,
    pub limit: Option<u32>,
}

/// How one recorded stretch of a microbatch model's cursor stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BatchState {
    Complete,
    /// A hole between completed partitions.
    Gap,
    /// Completed at another version than the newest replay requirement covering it.
    ReplayRequired,
}

/// One stretch of the cursor, as raw bound texts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CoverageBatch {
    pub start: String,
    pub end: String,
    pub state: BatchState,
    /// The run that executed the latest completion here; absent for gaps and external completions.
    pub run_id: Option<String>,
}

/// Recorded coverage of one model's current relation; tracked only for concurrent microbatch models.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct MicrobatchCoverage {
    pub model: String,
    pub target_name: String,
    pub physical_generation_id: String,
    pub cursor_column: String,
    pub cursor_type: String,
    pub batch_size: String,
    /// Start of the earliest completed partition.
    pub earliest: String,
    /// End of the completed range that starts at `earliest` without a hole.
    pub contiguous_frontier: Option<String>,
    /// Holes between completed partitions, oldest first.
    pub known_gaps: Vec<CoverageBatch>,
    /// The newest batches, oldest first.
    pub batches: Vec<CoverageBatch>,
    /// Whether older batches were left out of `batches`.
    pub batches_truncated: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoverageQuery {
    pub limit: Option<u32>,
}

/// Estimated query cost of one group, such as a job, a warehouse size or a node.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CostGroup {
    /// The group's name; None for builds no server run started, or a resource without a warehouse.
    pub key: Option<String>,
    pub credits: f64,
    /// None when any of the group's observations had no configured credit price.
    pub usd: Option<f64>,
    pub seconds: f64,
    /// Builds that contributed, counted once each.
    pub runs: i64,
}

/// A target's estimated query cost over a window, from the latest observation of each run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CostSummaryRecord {
    pub since: DateTime<Utc>,
    pub credits: f64,
    pub usd: Option<f64>,
    /// `config`, `rate_sheet`, `list_price` (also when only some are) or `mixed`; None without dollars.
    pub usd_per_credit_source: Option<String>,
    pub runs: i64,
    /// Runs whose cost is still pending or partial, which a later build re-reads.
    pub incomplete_runs: i64,
    pub by_job: Vec<CostGroup>,
    pub by_warehouse_size: Vec<CostGroup>,
    /// Every node that ran, keyed `<resource_type>:<resource_name>` like catalog node keys.
    pub by_node: Vec<CostGroup>,
}

/// One build's estimated query cost of one node, across every warehouse it used.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct NodeCostRecord {
    pub run_id: String,
    pub orchestration_run_id: Option<String>,
    pub run_started_at: DateTime<Utc>,
    /// The collection status of the whole build.
    pub status: String,
    pub credits: f64,
    pub usd: Option<f64>,
    /// Where the build's price per credit came from: `config`, `rate_sheet` or `list_price`.
    pub usd_per_credit_source: Option<String>,
    pub seconds: f64,
    pub query_count: i64,
}

/// The price the dollars of a cost read use, and where it came from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CostPrice {
    pub usd_per_credit: f64,
    /// `config` (`[cost] usd_per_credit`), `rate_sheet`, `list_price` (also when only some) or `mixed`.
    pub source: String,
}

/// One job's estimated query cost on one node: in the period, and in the period before it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CostFactRecord {
    /// None for builds no server run started.
    pub job: Option<String>,
    /// `<kind>:<name>`, like catalog node keys.
    pub node_key: String,
    /// The node's folder as `costFolder` names it; empty at the top of `sql/models`.
    pub folder: String,
    pub credits: f64,
    pub previous_credits: f64,
    pub usd: Option<f64>,
    pub previous_usd: Option<f64>,
    pub seconds: f64,
    /// Builds in the period, counted once each.
    pub runs: i64,
    pub queries: i64,
    pub bytes_scanned: i64,
}

/// Credits per day of the period, oldest first, for one group.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CostSeriesRecord {
    /// The job, or top-level folder; None for builds no server run started.
    pub key: Option<String>,
    pub credits: Vec<f64>,
}

/// A selection's estimated query cost over a period, job by node, with daily series.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CostSelectionRecord {
    /// The publication the selection was evaluated against; None before the first one.
    pub snapshot_id: Option<Uuid>,
    pub since: DateTime<Utc>,
    pub days: u32,
    /// The period's days, `YYYY-MM-DD` in UTC, oldest first; every series follows them.
    pub dates: Vec<String>,
    /// Why `sqb` refuses the selection; facts and series are then empty.
    pub error: Option<dagnet_server::runs::models::SelectionProblem>,
    /// None when any observation had no configured credit price.
    pub price: Option<CostPrice>,
    pub credits: f64,
    pub previous_credits: f64,
    pub usd: Option<f64>,
    pub previous_usd: Option<f64>,
    /// Builds in the period that spent cost on a selected node.
    pub runs: i64,
    /// Of those, builds whose cost is still pending or partial.
    pub incomplete_runs: i64,
    pub queries: i64,
    pub seconds: f64,
    pub bytes_scanned: i64,
    pub facts: Vec<CostFactRecord>,
    pub job_daily: Vec<CostSeriesRecord>,
    pub folder_daily: Vec<CostSeriesRecord>,
}

/// One group a batch of daily series asks for: the cost of selected nodes matching every field given.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CostSeriesGroup {
    #[serde(default)]
    pub job: Option<String>,
    /// Builds no server run started.
    #[serde(default)]
    pub manual: bool,
    /// The folder or one under it.
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub node_key: Option<String>,
}

/// Daily series for a batch of groups, in their order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CostSeriesBatch {
    pub dates: Vec<String>,
    pub series: Vec<Vec<f64>>,
}

/// A failed run's facts from its Recall history, for its `run_failed` event.
#[derive(Debug, Default)]
pub(crate) struct RunFailureRecall {
    /// The first error-severity audit failures that weren't let through, by name.
    pub(crate) audits: Vec<crate::runs::models::RunAuditFailure>,
    pub(crate) audit_count: i64,
    /// The error type and redacted text of the run's failing invocation, if one reported an error.
    pub(crate) invocation_error: Option<(Option<String>, Option<String>)>,
    /// The worker phases the run reported, such as `compiled` and `started_execution`.
    pub(crate) phases: std::collections::BTreeSet<String>,
}

/// Warehouse statement metadata of a run: kind, timing, counts and outcome, never the SQL text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunStatementRecord {
    pub invocation_id: String,
    pub statement_id: String,
    pub resource_id: Option<String>,
    pub resource_name: Option<String>,
    pub resource_kind: Option<String>,
    pub intent: Option<String>,
    pub statement_kind: Option<String>,
    pub purpose: Option<String>,
    pub query_id: Option<String>,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
    pub outcome: Option<String>,
    pub error_type: Option<String>,
    pub error_code: Option<String>,
    pub duration_ms: Option<f64>,
    pub row_count: Option<i64>,
    pub affected_rows: Option<i64>,
    pub sql_available: bool,
    pub sql_unavailable_reason: Option<String>,
    /// Where the read that listed it stopped: pass it as `after` to read only the statements that changed since.
    pub cursor: i64,
}

/// One statement's executed SQL; `sql` is null when capture was off or retention dropped it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunStatementSql {
    pub statement_id: String,
    pub sql: Option<String>,
}

/// Captured output and error text of a run's invocations; both can quote warehouse data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunOutput {
    /// The newest captured lines per invocation, oldest first.
    pub lines: Vec<RunOutputLine>,
    /// Invocation failures and error diagnostics, oldest first.
    pub errors: Vec<RunErrorText>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunOutputLine {
    pub invocation_id: String,
    pub sequence: i64,
    pub stream: String,
    pub occurred_at: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunErrorText {
    pub invocation_id: String,
    pub occurred_at: Option<String>,
    pub error_type: Option<String>,
    pub message: String,
}
