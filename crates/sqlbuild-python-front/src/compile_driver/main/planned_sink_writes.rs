//! For each sink a plan delivers, the connection it writes through and the tables it writes, as its privilege check reads them.

use std::collections::{BTreeMap, HashMap};

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::compile_driver::_helpers::sink_deliveries::{
    delivering_sinks, planned_declarations, sink_writes, target_sink_keys,
};
use crate::compile_driver::models::ProjectConfiguration;

/// `{sink: (connection, kind, settings, tables, write_strategy, cursor)}` for each sink `plan` delivers on `target` through a connection, as `sink_writes` reads it.
pub fn planned_sink_writes<'py>(
    discovered: &Bound<'py, PyAny>,
    (project, plan): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    target: &str,
) -> PyResult<Bound<'py, PyDict>> {
    let py: Python<'py> = discovered.py();
    let writes: Bound<'py, PyDict> = PyDict::new(py);
    let planned: HashMap<(String, String), String> = delivering_sinks(plan)?;
    if planned.is_empty() {
        return Ok(writes);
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
    for model in native_field(discovered, "model_files")?.try_iter()? {
        for (sink, node) in planned_declarations(&config, &model?, &planned)? {
            let Some(keys) = keys.get(&sink.sink) else {
                continue;
            };
            if let Some(sink) = sink_writes(&config, effective_vars.cast()?, (sink, keys, target))?
            {
                writes.set_item(node, sink)?;
            }
        }
    }
    Ok(writes)
}
