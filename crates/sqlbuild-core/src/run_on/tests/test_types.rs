use crate::run_on::models::{LocalRefusal, RunOn, RunOnDecision, RunOnLayers};
use crate::run_output::models::{ExplainRow, HeaderCause};

pub(super) struct ResolveTestCase {
    pub(super) description: &'static str,
    pub(super) layers: RunOnLayers,
    pub(super) expected_run_on: RunOn,
}

pub(super) struct RenderTestCase {
    pub(super) description: &'static str,
    pub(super) decisions: Vec<RunOnDecision>,
    /// Whether the refusals stop the tests running, as under `--run-on local`.
    pub(super) errors: bool,
    pub(super) verbose: bool,
    pub(super) columns: usize,
    pub(super) expected_text: &'static str,
}

pub(super) struct CausesTestCase {
    pub(super) description: &'static str,
    pub(super) decisions: Vec<RunOnDecision>,
    pub(super) expected_causes: Vec<HeaderCause>,
    pub(super) expected_rows: Vec<ExplainRow>,
}

pub(super) struct InspectionTestCase {
    pub(super) description: &'static str,
    pub(super) decision: RunOnDecision,
    pub(super) expected_line: &'static str,
}

pub(super) struct JsonTestCase {
    pub(super) description: &'static str,
    pub(super) decisions: Vec<RunOnDecision>,
    pub(super) expected_checks: serde_json::Value,
    pub(super) expected_summary: serde_json::Value,
    pub(super) expected_refusals: serde_json::Value,
}

pub(super) struct ReadTestCase {
    pub(super) description: &'static str,
    pub(super) runner_json: &'static str,
    pub(super) expected_decisions: Option<Vec<(Option<String>, i64)>>,
}

pub(super) struct LocalRefusalTestCase {
    pub(super) description: &'static str,
    pub(super) mode: RunOn,
    pub(super) expected_decision: RunOnDecision,
}

pub(super) struct EarlierRefusalTestCase {
    pub(super) description: &'static str,
    pub(super) decisions: Vec<RunOnDecision>,
    pub(super) during_run: LocalRefusal,
    pub(super) expected_decisions: Vec<RunOnDecision>,
}

pub(super) struct HeaderTestCase {
    pub(super) description: &'static str,
    pub(super) decisions: Vec<RunOnDecision>,
    pub(super) mode: RunOn,
    pub(super) explain: bool,
    pub(super) expected_counts: (usize, usize, usize),
    pub(super) expected_causes: usize,
    pub(super) expected_explain_rows: usize,
}

pub(super) struct ExecutionEnginesTestCase {
    pub(super) description: &'static str,
    pub(super) decisions: Vec<RunOnDecision>,
    pub(super) mode: RunOn,
    pub(super) expected_engines: Option<&'static str>,
}

pub(super) struct SummaryTestCase {
    pub(super) description: &'static str,
    pub(super) decisions: Vec<RunOnDecision>,
    pub(super) columns: usize,
    pub(super) expected_text: &'static str,
    pub(super) expected_max_lines: usize,
    /// Text the summary prints exactly once.
    pub(super) expected_once: &'static [&'static str],
}

pub(super) struct FullReportTestCase {
    pub(super) description: &'static str,
    pub(super) decisions: Vec<RunOnDecision>,
    /// Text of every cause the full report must show.
    pub(super) expected_causes: Vec<String>,
    /// Text the report prints exactly once.
    pub(super) expected_once: &'static [&'static str],
    /// How many distinct tests `--json` lists across its refusals.
    pub(super) expected_json_tests: usize,
}

/// `local_refusal_report` into a project whose refusals file can or can't be written.
pub(super) struct LocalReportTestCase {
    pub(super) description: &'static str,
    /// The project directory's name under the temporary directory.
    pub(super) project: &'static str,
    /// Create the project: a directory, or a plain file that nothing can be written under.
    pub(super) prepare: fn(&std::path::Path) -> std::io::Result<()>,
    /// Text the printed report must contain.
    pub(super) expected_fragments: &'static [&'static str],
    /// Whether the refusals file holds the full report afterwards.
    pub(super) expected_file: bool,
}
