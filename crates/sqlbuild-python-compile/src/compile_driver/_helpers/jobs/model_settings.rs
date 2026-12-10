//! A text setting the SQL models' own headers give.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_analysis::assembly::project::types::ObjectKey;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_project::graph::main::nodes::native_key::native_key;
use sqlbuild_python_project::planner_phases::main::config_str::config_str;

/// Each model that sets `setting` itself, with its text.
pub(crate) fn model_settings(
    project: &Bound<'_, PyAny>,
    setting: &str,
) -> PyResult<Vec<(ObjectKey, String)>> {
    let mut models: Vec<(ObjectKey, String)> = Vec::new();
    for model in native_field(project, "models")?.try_iter()? {
        let model: Bound<'_, PyAny> = model?;
        if let Some(text) = config_str(&model, setting)? {
            models.push((native_key(&native_field(&model, "key")?)?, text));
        }
    }
    Ok(models)
}
