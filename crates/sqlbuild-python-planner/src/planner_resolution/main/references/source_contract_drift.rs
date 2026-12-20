//! Source contract drift.

use crate::planner_resolution::_helpers::references::drift::{affected_models, selected_readers};
use crate::planner_resolution::_helpers::references::sources::source_contract_violations;
use crate::planner_resolution::models::ContractViolation;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_python_base::native_host::models::Dialect;
use std::collections::{BTreeSet, HashSet};

/// Selected models' drifted sources' `S401`/`S404` errors, and the models that read those sources.
pub fn source_contract_drift<'py>(
    project: &Bound<'py, PyAny>,
    lookups: (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    dialect: &Bound<'py, Dialect>,
    selected_keys: &Bound<'py, PyAny>,
) -> PyResult<(Vec<ContractViolation>, HashSet<String>)> {
    let readers = selected_readers(project, selected_keys)?;
    let names: BTreeSet<String> = readers
        .iter()
        .flat_map(|reader| reader.sources.iter().cloned())
        .collect();
    let violations = source_contract_violations(lookups, dialect, &names)?;
    let drifted: HashSet<String> = violations.iter().map(|(name, _)| name.clone()).collect();
    Ok((
        violations
            .into_iter()
            .map(|(_, violation)| violation)
            .collect(),
        affected_models(&readers, &drifted),
    ))
}
