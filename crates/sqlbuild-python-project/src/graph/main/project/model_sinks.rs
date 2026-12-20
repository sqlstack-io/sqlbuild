//! The sinks one model lists, each read as SQLBuild reads its entry.

use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_model_config::model_sinks::main::model_sink_entries::model_sink_entries;
use sqlbuild_model_config::model_sinks::models::ModelSinkEntry;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_front::model_config::models::PyNode;

use crate::graph::constants::SINKS_CONFIG_KEY;

/// `model`'s name with each entry of the `sinks` its config lists, none when it lists none.
pub fn model_sinks(model: &Bound<'_, PyAny>) -> PyResult<Vec<(String, ModelSinkEntry)>> {
    let values: Bound<'_, PyAny> = native_field(&native_field(model, "config")?, "values")?;
    let Some(sinks) = values.cast::<PyDict>()?.get_item(SINKS_CONFIG_KEY)? else {
        return Ok(Vec::new());
    };
    let name: String = native_field(model, "name")?.extract()?;
    let entries: Vec<ModelSinkEntry> = model_sink_entries(&name, &PyNode(sinks))
        .map_err(|error| PyValueError::new_err(error.message))?;
    Ok(entries
        .into_iter()
        .map(|entry| (name.clone(), entry))
        .collect())
}
