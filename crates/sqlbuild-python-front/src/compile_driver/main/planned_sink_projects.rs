//! For each sink a plan delivers, the SQLLoad project it delivers as, the session it reads its model through, its destination, and the DuckDB or MotherDuck connection SQLBuild opens for it.

use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::compile_driver::_helpers::load_defaults::{project_load_defaults, with_load_defaults};
use crate::compile_driver::_helpers::sink_deliveries::{
    delivery_record, each_planned_sink, sink_delivery,
};

/// `{sink: (project text, session, destination, opened)}` for each sink `plan` delivers on `target`, its entry given the project's load defaults (`auto_widen`, `on_sub_millisecond`) it doesn't set, reading the model's table where `locations`, called only when a sink delivers, puts it on `target`, never a deferred one, as the compile check reads it, through its connection with its templates expanded. `opened` is `(session, kind, config)` for a sink into a DuckDB or MotherDuck connection, which SQLBuild opens with its own DuckDB for SQLLoad to write through that session, its config as `connection_config` resolves a connection's `(kind, settings)`; else `None`.
pub fn planned_sink_projects<'py>(
    discovered: &Bound<'py, PyAny>,
    (project, plan, locations): (
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
        impl FnOnce() -> PyResult<Bound<'py, PyAny>>,
    ),
    (target, connection_config): (
        &str,
        impl Fn(&str, &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>>,
    ),
) -> PyResult<Bound<'py, PyDict>> {
    let py: Python<'py> = discovered.py();
    let projects: Bound<'py, PyDict> = PyDict::new(py);
    let defaults: toml::Table = project_load_defaults(project)?;
    each_planned_sink(
        (discovered, project, plan),
        target,
        locations,
        |(config, effective_vars, locations), (mut sink, keys, node)| {
            sink.settings = with_load_defaults(std::mem::take(&mut sink.settings), &defaults);
            let relation: Option<String> =
                native_field(&locations.get_item(&sink.model)?, "qualified_name")?.extract()?;
            let Some(relation) = relation else {
                return Err(PyValueError::new_err(format!(
                    "sink {node} can't deliver: model {} has no relation on target {target}",
                    sink.model
                )));
            };
            let delivery = sink_delivery(config, effective_vars, (sink, keys, target), &relation)?;
            projects.set_item(node, delivery_record(py, delivery, &connection_config)?)
        },
    )?;
    Ok(projects)
}
