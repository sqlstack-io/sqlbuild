//! Errors for references a SQL unit test's chain reads without a mock.

use std::collections::HashSet;

use crate::compiler::_helpers::sql_tests::markers::{ProtectedRanges, marker_names_in};
use crate::compiler::_helpers::sql_tests::planning::SqlTestPatterns;
use crate::compiler::constants::{DBT_REF_FUNCTION, REF_FUNCTION, SEED_FUNCTION, SOURCE_FUNCTION};
use crate::compiler::models::SqlTestPlanWarning;

pub(crate) struct UnresolvedReferenceRequest<'a> {
    pub(crate) sql: &'a str,
    pub(crate) test_name: &'a str,
    pub(crate) model_name: &'a str,
    pub(crate) patterns: &'a SqlTestPatterns,
    pub(crate) reported: &'a mut HashSet<(&'static str, String)>,
}

/// Report each unmocked reference once per test, attributed to the first step reaching it.
pub(crate) fn unresolved_reference_warnings(
    request: UnresolvedReferenceRequest<'_>,
) -> Vec<SqlTestPlanWarning> {
    let UnresolvedReferenceRequest {
        sql,
        test_name,
        model_name,
        patterns,
        reported,
    } = request;
    if !patterns.test_reference.is_match(sql) {
        return Vec::new();
    }
    let mut warnings: Vec<SqlTestPlanWarning> = Vec::new();
    let mut warn = |kind: &'static str, name: String, message: String| {
        if reported.insert((kind, name)) {
            warnings.push(SqlTestPlanWarning {
                model_name: Some(model_name.to_string()),
                severity: "error",
                message,
            });
        }
    };
    let mut protected = ProtectedRanges::new(&patterns.lexical, sql);
    for name in marker_names_in(&patterns.reference, &mut protected) {
        let message = format!(
            "test '{test_name}': model '{model_name}' references __ref(\"{name}\") which has no mock and is not in the expected chain"
        );
        warn(REF_FUNCTION, name, message);
    }
    for (pattern, function_name) in [
        (&patterns.source, SOURCE_FUNCTION),
        (&patterns.seed, SEED_FUNCTION),
    ] {
        for name in marker_names_in(pattern, &mut protected) {
            let message = format!(
                "test '{test_name}': model '{model_name}' references {function_name}(\"{name}\") which has no mock"
            );
            warn(function_name, name, message);
        }
    }
    for captures in patterns.dbt_reference.captures_iter(sql) {
        let Some(full) = captures.get(0) else {
            continue;
        };
        if protected.contains(full.start()) {
            continue;
        }
        let Some(first) = captures.get(1).map(|value| value.as_str()) else {
            continue;
        };
        let name = captures.get(2).map_or_else(
            || first.to_string(),
            |second| format!("{first}__{}", second.as_str()),
        );
        let message = format!(
            "test '{test_name}': model '{model_name}' references __dbt_ref__{name} which has no mock"
        );
        warn(DBT_REF_FUNCTION, name, message);
    }
    warnings
}
