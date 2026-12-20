//! For each sink a plan delivers, the SQLLoad project it delivers as, the session it reads its model through, and its destination.

use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::compile_driver::_helpers::sink_deliveries::{each_planned_sink, sink_delivery};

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
    let projects: Bound<'py, PyDict> = PyDict::new(discovered.py());
    each_planned_sink(
        (discovered, project, plan),
        target,
        locations,
        |(config, effective_vars, locations), (sink, keys, node)| {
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
                sink_delivery(config, effective_vars, (sink, keys, target), &relation)?,
            )
        },
    )?;
    Ok(projects)
}
