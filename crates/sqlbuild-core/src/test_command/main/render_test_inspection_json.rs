//! `sqb test --inspect --json` and `sqb scenario test --inspect --json`: the plan's routing as JSON.

use crate::run_on::models::RunOnDecision;
use crate::test_command::constants::ERROR_SEVERITY;
use crate::test_command::models::{TestInspectionEntry, TestPlanWarning};
use serde_json::{Value, json};

/// Each case's routing, the plan's: `empty`, `unresolved`, `warehouse` or `local`, and the exit code.
#[must_use]
pub fn render_test_inspection_json(
    command: &str,
    entries: &[TestInspectionEntry],
    warnings: &[TestPlanWarning],
) -> (String, i32) {
    let errors: usize = warnings
        .iter()
        .filter(|warning| warning.severity == ERROR_SEVERITY)
        .count();
    let decided: Vec<Option<&RunOnDecision>> =
        entries.iter().map(|entry| entry.run_on.as_ref()).collect();
    let routing: &str = if entries.is_empty() {
        "empty"
    } else if errors > 0 || decided.iter().any(Option::is_none) {
        "unresolved"
    } else if decided.iter().flatten().any(|decision| !decision.local()) {
        "warehouse"
    } else {
        "local"
    };
    let mut warehouse_functions: Vec<&str> = Vec::new();
    let cases: Vec<Value> = entries
        .iter()
        .map(|entry| {
            let run_on: Option<&str> = entry.run_on.as_ref().map(|d| d.run_on.as_str());
            if entry
                .run_on
                .as_ref()
                .is_some_and(|decision| !decision.local())
            {
                for function in &entry.functions {
                    if !warehouse_functions.contains(&function.as_str()) {
                        warehouse_functions.push(function);
                    }
                }
            }
            json!({
                "name": entry.label,
                "run_on": run_on,
                "reason": entry.run_on.as_ref().and_then(RunOnDecision::reason),
                "refusals": entry.run_on.as_ref().map_or_else(Vec::new, |decision| {
                    decision.refusals.iter().map(|refusal| json!({
                        "code": refusal.code,
                        "category": refusal.category,
                        "construct": refusal.construct,
                        "reason": refusal.reason,
                        "help": refusal.help,
                    })).collect()
                }),
                "functions": entry.functions,
                "selected_because": entry.selection_reasons,
            })
        })
        .collect();
    let document: Value = json!({
        "command": command,
        "routing": routing,
        "selected": entries.len(),
        "errors": errors,
        "warehouse_setup": {
            "needed": routing == "warehouse",
            "functions": warehouse_functions,
        },
        "cases": cases,
        "warnings": warnings.iter().map(|warning| json!({
            "severity": warning.severity,
            "message": warning.message,
        })).collect::<Vec<Value>>(),
    });
    (format!("{document:#}\n"), i32::from(errors > 0))
}
