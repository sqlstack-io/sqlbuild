//! `sqb scenario test --inspect --json`: each scenario's routing as JSON.

use crate::run_on::models::{RunOn, RunOnDecision};
use crate::test_command::main::render_test_inspection_json::render_test_inspection_json;
use crate::test_command::models::TestInspectionEntry;

/// The JSON document and exit code for the scenarios `decisions` route under `mode`.
#[must_use]
pub fn render_scenario_inspection_json(decisions: &[RunOnDecision], mode: RunOn) -> (String, i32) {
    let entries: Vec<TestInspectionEntry> = decisions
        .iter()
        .map(|decision| TestInspectionEntry {
            label: decision.name.clone(),
            functions: decision.functions.clone(),
            run_on: Some(decision.clone()),
            ..TestInspectionEntry::default()
        })
        .collect();
    render_test_inspection_json("scenario test", &entries, &[], mode)
}
