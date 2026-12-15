//! `sqb test --inspect --json` and `sqb scenario test --inspect --json`: the plan's routing as JSON.

use crate::run_on::constants::LOCAL;
use crate::run_on::models::{RunOn, RunOnDecision};
use crate::test_command::constants::ERROR_SEVERITY;
use crate::test_command::models::{TestInspectionEntry, TestPlanWarning};
use serde_json::{Value, json};

/// Each case's routing, the plan's: `empty`, `unresolved`, `warehouse` or `local`, and the exit code.
/// `--run-on local` never uses the warehouse: a refused case is reported local with its refusals.
#[must_use]
pub fn render_test_inspection_json(
    command: &str,
    entries: &[TestInspectionEntry],
    warnings: &[TestPlanWarning],
    mode: RunOn,
) -> (String, i32) {
    let on_warehouse = |decision: &RunOnDecision| mode != RunOn::Local && !decision.local();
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
    } else if decided
        .iter()
        .flatten()
        .any(|decision| on_warehouse(decision))
    {
        "warehouse"
    } else {
        "local"
    };
    let mut warehouse_functions: Vec<&str> = Vec::new();
    for entry in entries {
        if !entry.run_on.as_ref().is_some_and(on_warehouse) {
            continue;
        }
        for function in &entry.functions {
            if !warehouse_functions.contains(&function.as_str()) {
                warehouse_functions.push(function);
            }
        }
    }
    let cases: Vec<Value> = entries.iter().map(|entry| case_json(entry, mode)).collect();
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

/// One case's routing: where it runs, why, what kept it off the local engine, and its functions.
fn case_json(entry: &TestInspectionEntry, mode: RunOn) -> Value {
    let decision: Option<&RunOnDecision> = entry.run_on.as_ref();
    json!({
        "name": entry.label,
        "run_on": decision.map(|decision| if mode == RunOn::Local { LOCAL } else { decision.run_on.as_str() }),
        "reason": decision.and_then(RunOnDecision::reason),
        "refusals": decision.map_or_else(Vec::new, refusals_json),
        "functions": entry.functions,
        "selected_because": entry.selection_reasons,
    })
}

/// The refusals in `decision`, each with its code, category, construct, reason and help.
fn refusals_json(decision: &RunOnDecision) -> Vec<Value> {
    decision
        .refusals
        .iter()
        .map(|refusal| {
            json!({
                "code": refusal.code,
                "category": refusal.category,
                "construct": refusal.construct,
                "reason": refusal.reason,
                "help": refusal.help,
            })
        })
        .collect()
}
