//! Check source contracts.

use crate::planner_resolution::_helpers::references::sources;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::native_host::models::Dialect;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_project::compiled_views::main::compiled_models::model_key::model_key;
use sqlbuild_python_project::compiled_views::main::compiled_models::references::references;
use sqlbuild_python_project::compiled_views::main::project::compiled_models::compiled_models;
use std::collections::BTreeSet;

/// `S401` or `S404` for a source a selected model reads whose declared columns the warehouse lacks.
pub fn check_source_contracts<'py>(
    project: &Bound<'py, PyAny>,
    lookups: (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    dialect: &Bound<'py, Dialect>,
    selected_keys: &Bound<'py, PyAny>,
) -> PyResult<()> {
    let mut names: BTreeSet<String> = BTreeSet::new();
    for model in compiled_models(project)?.try_iter()? {
        let model = model?;
        if !selected_keys.contains(model_key(&model)?)? {
            continue;
        }
        for reference in references(&model)?.try_iter()? {
            let reference = reference?;
            if native_field(&reference, "ref_kind")?.eq("source")? {
                names.insert(native_field(&reference, "ref_name")?.extract()?);
            }
        }
    }
    sources::check_source_contracts(lookups, dialect, &names)
}
