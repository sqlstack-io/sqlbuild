//! Frozen selection, executor callbacks and completion belong to one verified worker build.

use std::collections::HashMap;

use pyo3::exceptions::PyRuntimeError;
use sqlbuild_core::models::CompiledResourceType;
use sqlbuild_orchestration::run_core::runs::models::NodeOutcome;

/// Failure outranks cancellation, then warnings, then success.
pub(crate) fn severity(outcome: NodeOutcome) -> u8 {
    match outcome {
        NodeOutcome::Skipped | NodeOutcome::NotRun => 0,
        NodeOutcome::Success => 1,
        NodeOutcome::Warn => 2,
        NodeOutcome::Cancelled => 3,
        NodeOutcome::Failed => 4,
    }
}

/// Each check in `checks` once, in the order first seen, with the most severe of its outcomes.
pub(crate) fn worst_per_check(checks: Vec<(String, NodeOutcome)>) -> Vec<(String, NodeOutcome)> {
    let mut worst: Vec<(String, NodeOutcome)> = Vec::new();
    let mut positions: HashMap<String, usize> = HashMap::new();
    for (key, outcome) in checks {
        match positions.get(&key) {
            Some(&position) if severity(outcome) > severity(worst[position].1) => {
                worst[position].1 = outcome;
            }
            Some(_) => {}
            None => {
                positions.insert(key.clone(), worst.len());
                worst.push((key, outcome));
            }
        }
    }
    worst
}

/// Whether a snapshot node key names a scalar or table function.
pub(crate) fn is_function(key: &str) -> bool {
    key.split_once(':').is_some_and(|(kind, _)| {
        [CompiledResourceType::Udf, CompiledResourceType::TableFn]
            .iter()
            .any(|function| function.as_str() == kind)
    })
}

pub(crate) fn poisoned() -> pyo3::PyErr {
    PyRuntimeError::new_err("worker build outcome lock is unavailable")
}
