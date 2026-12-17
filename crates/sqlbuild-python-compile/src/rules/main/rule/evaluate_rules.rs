//! Evaluate independent rule phases concurrently, then finalize their combined findings.

use crate::rules::_helpers::rule::rule_dispatch;
use crate::rules::models::RuleRunRequest;
use pyo3::prelude::{Bound, PyAny, PyResult};

/// Evaluate independent rule phases concurrently, then finalize their combined findings.
#[inline]
pub fn evaluate_rules<'py>(request: &RuleRunRequest<'py>) -> PyResult<Bound<'py, PyAny>> {
    rule_dispatch::evaluate_rules(request)
}
