//! The counts of a build's nodes, tests and audits, as its footer and JSON summary report them.

use crate::build_progress::_helpers::footer::build_audits;
use crate::build_progress::constants::{
    ERROR, FAILED, INSUFFICIENT, NOT_RUN, PASS, SKIPPED, TIMEOUT_CODE, TIMEOUT_OUTCOME, WARN,
};
use crate::build_progress::models::{
    BuildResultCounts, BuildResultText, PythonNodeText, StatusCounts,
};

/// Count each node once by its status, and each test and audit by its outcome.
#[must_use]
pub fn count_build_results(
    result: &BuildResultText,
    python: &[PythonNodeText],
) -> BuildResultCounts {
    let mut nodes: StatusCounts = StatusCounts::default();
    for model in &result.models {
        if model.status == FAILED && model.error.code.as_deref() == Some(TIMEOUT_CODE) {
            nodes.timeout += 1;
        } else {
            nodes.count_node(&model.status, !model.warnings.is_empty());
        }
    }
    for seed in &result.seeds {
        nodes.count_node(&seed.status, false);
    }
    for function in &result.functions {
        nodes.count_node(&function.status, !function.warnings.is_empty());
    }
    for load in &result.loads {
        nodes.count_node(&load.status, !load.warnings.is_empty());
    }
    for node in python {
        nodes.count_node(&node.status, !node.warnings.is_empty());
    }
    let mut audits: StatusCounts = StatusCounts::default();
    for audit in build_audits(result) {
        match audit.outcome.as_str() {
            PASS => audits.pass += 1,
            WARN => audits.warn += 1,
            ERROR if audit.ignored => audits.ignored += 1,
            ERROR => audits.fail += 1,
            INSUFFICIENT => audits.insufficient += 1,
            SKIPPED => audits.skip += 1,
            NOT_RUN => audits.not_run += 1,
            _ => {}
        }
    }
    let mut tests: StatusCounts = StatusCounts::default();
    for test in &result.tests {
        match test.outcome.as_str() {
            PASS => tests.pass += 1,
            TIMEOUT_OUTCOME => tests.timeout += 1,
            _ => tests.fail += 1,
        }
    }
    BuildResultCounts {
        nodes,
        tests,
        audits,
    }
}
