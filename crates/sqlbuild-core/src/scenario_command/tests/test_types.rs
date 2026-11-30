use std::path::PathBuf;

use crate::nested_progress::models::NestedChildRow;
use crate::scenario_command::errors::ScenarioCommandError;
use crate::scenario_command::models::{
    LocalRuntimeInputs, NamespaceCandidates, ScenarioFile, ScenarioNamespace, ScenarioResultRow,
    ScenarioTestFlags, WarehouseRuntimeInputs,
};

pub(super) struct NamespaceTestCase {
    pub(super) description: &'static str,
    pub(super) candidates: NamespaceCandidates,
    pub(super) expected_namespace: Result<ScenarioNamespace, ScenarioCommandError>,
}

pub(super) struct SelectionTestCase {
    pub(super) description: &'static str,
    pub(super) scenario_files: Vec<ScenarioFile>,
    pub(super) selectors: Vec<String>,
    pub(super) exclude: Vec<String>,
    pub(super) expected_names: Result<Vec<&'static str>, (&'static str, &'static str)>,
}

pub(super) struct FlagsTestCase {
    pub(super) description: &'static str,
    pub(super) flags: ScenarioTestFlags,
    pub(super) expected_code: Option<&'static str>,
}

pub(super) struct ChildRowsTestCase {
    pub(super) description: &'static str,
    pub(super) row: ScenarioResultRow,
    pub(super) expected_rows: Vec<NestedChildRow>,
}

pub(super) struct RetainedTestCase {
    pub(super) description: &'static str,
    pub(super) rows: Vec<ScenarioResultRow>,
    /// `--retain`, then `--verbose`.
    pub(super) flags: (bool, bool),
    pub(super) expected_text: &'static str,
}

pub(super) struct NamespaceLineTestCase {
    pub(super) description: &'static str,
    pub(super) namespace: ScenarioNamespace,
    pub(super) expected_text: &'static str,
}

pub(super) struct WarehouseArtifactsTestCase {
    pub(super) description: &'static str,
    pub(super) inputs: WarehouseRuntimeInputs,
    pub(super) expected_artifacts: Vec<(PathBuf, &'static str)>,
}

pub(super) struct LocalArtifactsTestCase {
    pub(super) description: &'static str,
    pub(super) inputs: LocalRuntimeInputs,
    pub(super) expected_artifacts: Vec<(PathBuf, &'static str)>,
}

pub(super) struct SqlAnalysisTestCase {
    pub(super) description: &'static str,
    pub(super) disabled_by_flag: bool,
    pub(super) guidance: Option<(String, String)>,
    pub(super) expected_error: Option<(&'static str, &'static str)>,
}

pub(super) struct TimestampTestCase {
    pub(super) description: &'static str,
    pub(super) epoch_seconds: i64,
    pub(super) expected_text: &'static str,
}
