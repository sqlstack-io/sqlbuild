//! Plain data of scenario command inputs, results and runtime artifacts.

use std::path::PathBuf;

/// The effective scenario run namespace and the configuration source it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioNamespace {
    pub value: Option<String>,
    pub source: String,
}

/// Every place a scenario run namespace can be set, from highest precedence to lowest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NamespaceCandidates {
    pub cli: Option<String>,
    pub env: Option<String>,
    pub local_config: Option<String>,
    pub project_config: Option<String>,
}

/// The `sqb scenario test` flags validated before the project is read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScenarioTestFlags {
    /// The run replays every scenario locally (`--run-on local`).
    pub local: bool,
    /// The run sends every scenario to the warehouse (`--run-on warehouse`).
    pub warehouse: bool,
    pub retain: bool,
}

/// A coded result error: its message with optional code and help.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodedText {
    pub code: Option<String>,
    pub message: String,
    pub help: Option<String>,
}

/// One expected-relation comparison of a scenario result; counts are `None` if it did not run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExpectedRow {
    pub model_name: String,
    pub failed: bool,
    pub actual_row_count: Option<i64>,
    pub expected_row_count: Option<i64>,
    pub mismatched_row_count: Option<i64>,
    pub missing_row_count: Option<i64>,
    pub error: Option<CodedText>,
}

/// One zero-row assertion of a scenario result.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssertionRow {
    pub name: String,
    pub failed: bool,
    /// `None` when the assertion query did not run.
    pub failing_row_count: Option<i64>,
    /// `str()` of the first failing sample row, when there is one.
    pub first_sample: Option<String>,
    pub error: Option<CodedText>,
}

/// A retained scenario relation: its artifact kind, logical name and physical relation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RetainedRelation {
    pub kind: String,
    pub logical_name: String,
    pub physical_name: String,
}

/// One finished scenario run as its result row shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScenarioResultRow {
    pub name: String,
    /// `PASS`/`FAIL`, or the local replay status.
    pub status: String,
    /// The run replayed snapshots locally.
    pub local: bool,
    pub duration_ms: Option<f64>,
    pub error: Option<CodedText>,
    pub retained: bool,
    /// The retained relation map, when the run has one.
    pub retained_relations: Option<Vec<RetainedRelation>>,
    pub local_duckdb_path: Option<String>,
    pub expected: Vec<ExpectedRow>,
    pub assertions: Vec<AssertionRow>,
}

/// One compiled scenario as selectors see it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScenarioFile {
    pub name: String,
    pub file_path: PathBuf,
    /// The scenario file path relative to the project.
    pub relative_path: PathBuf,
}

/// Scenario selectors and exclusions with the project they are relative to.
#[derive(Clone, Copy, Debug)]
pub struct ScenarioSelection<'a> {
    pub selectors: &'a [String],
    pub exclude: &'a [String],
    pub project_dir: &'a std::path::Path,
}

/// One runtime SQL artifact: its path under the scenario run directory and its SQL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeArtifact {
    pub relative_path: PathBuf,
    pub sql: String,
}

/// SQL statements a fixture executed, with its artifact kind and logical name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FixtureStatements {
    pub kind: String,
    pub logical_name: String,
    pub statements: Vec<String>,
}

/// SQL statements a seed or model executed, with its path or name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NamedStatements {
    pub name: String,
    pub statements: Vec<String>,
}

/// A planned model whose executed SQL is written under `models/`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModelArtifactEntry {
    pub name: String,
    pub relative_path: PathBuf,
}

/// The planned expected comparisons and assertions of a scenario.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExpectationSql {
    /// Each expected model with its rendered comparison SQL.
    pub expected: Vec<(String, String)>,
    /// Each assertion with its authored SQL.
    pub assertions: Vec<(String, String)>,
}

/// Everything a warehouse scenario run writes under `target/run/scenarios/<name>/`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WarehouseRuntimeInputs {
    pub prepare_cleanup: Option<Vec<String>>,
    pub fixtures: Vec<FixtureStatements>,
    pub seeds: Vec<NamedStatements>,
    pub models: Vec<NamedStatements>,
    pub model_entries: Vec<ModelArtifactEntry>,
    pub expectations: ExpectationSql,
    pub final_cleanup: Option<Vec<String>>,
}

/// A function a local replay created, with its rendered statements.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FunctionStatements {
    pub relative_path: PathBuf,
    pub language: String,
    pub statements: Vec<String>,
}

/// Everything a local scenario run writes under `target/run/scenarios/<name>/local/`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalRuntimeInputs {
    /// The converted fixtures, created as DuckDB tables in planned order.
    pub fixtures: Vec<FixtureStatements>,
    pub functions: Vec<FunctionStatements>,
    /// Each planned model's relative path and resolved SQL.
    pub models: Vec<(PathBuf, String)>,
    pub expectations: ExpectationSql,
}
