//! For each sink a plan delivers, the SQLLoad project it delivers as, the session it reads its model through, and its destination.

use std::collections::{BTreeMap, HashMap};

use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::compile_driver::_helpers::sink_deliveries::{
    delivering_sinks, planned_declarations, sink_delivery, target_sink_keys,
};
use crate::compile_driver::models::ProjectConfiguration;

/// `{sink: (project text, session, destination)}` for each sink `plan` delivers on `target`, reading the model's table where `locations`, called only when a sink delivers, puts it on `target`, never a deferred one, as the compile check reads it, through its connection with its templates expanded.
pub fn planned_sink_projects<'py>(
    discovered: &Bound<'py, PyAny>,
    (project, plan, locations): (
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
        impl FnOnce() -> PyResult<Bound<'py, PyAny>>,
    ),
    target: &str,
) -> PyResult<Bound<'py, PyDict>> {
    let py: Python<'py> = discovered.py();
    let projects: Bound<'py, PyDict> = PyDict::new(py);
    let planned: HashMap<(String, String), String> = delivering_sinks(plan)?;
    if planned.is_empty() {
        return Ok(projects);
    }
    let (project_dir, project_config, local_config) = (
        native_field(discovered, "project_dir")?,
        native_field(discovered, "project_config")?,
        native_field(discovered, "local_config")?,
    );
    let config = ProjectConfiguration {
        project_dir: &project_dir,
        project_config: &project_config,
        local_config: &local_config,
    };
    let keys: BTreeMap<String, toml::Table> = target_sink_keys(&config, target)?;
    let effective_vars: Bound<'py, PyAny> = native_field(project, "effective_vars")?;
    let locations: Bound<'py, PyAny> = locations()?;
    for model in native_field(discovered, "model_files")?.try_iter()? {
        for (sink, node) in planned_declarations(&config, &model?, &planned)? {
            let Some(keys) = keys.get(&sink.sink) else {
                continue;
            };
            let relation: Option<String> =
                native_field(&locations.get_item(&sink.model)?, "qualified_name")?.extract()?;
            let Some(relation) = relation else {
                return Err(PyValueError::new_err(format!(
                    "sink {node} can't deliver: model {} has no relation on target {target}",
                    sink.model
                )));
            };
            projects.set_item(
                node,
                sink_delivery(
                    &config,
                    effective_vars.cast()?,
                    (sink, keys, target),
                    &relation,
                )?,
            )?;
        }
    }
    Ok(projects)
}
