//! For each sink a plan delivers, the connection it writes through and the tables it writes, as its privilege check reads them.

use pyo3::prelude::{Bound, PyAny, PyResult};
use pyo3::types::{PyDict, PyDictMethods};

use crate::compile_driver::_helpers::sink_deliveries::{each_planned_sink, sink_writes};

/// `{sink: (connection, kind, settings, tables, write_strategy, cursor)}` for each sink `plan` delivers on `target` through a connection, as `sink_writes` reads it.
pub fn planned_sink_writes<'py>(
    discovered: &Bound<'py, PyAny>,
    (project, plan): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    target: &str,
) -> PyResult<Bound<'py, PyDict>> {
    let writes: Bound<'py, PyDict> = PyDict::new(discovered.py());
    each_planned_sink(
        (discovered, project, plan),
        target,
        || Ok(()),
        |(config, effective_vars, _), (sink, keys, node)| match sink_writes(
            config,
            effective_vars,
            (sink, keys, target),
        )? {
            Some(sink) => writes.set_item(node, sink),
            None => Ok(()),
        },
    )?;
    Ok(writes)
}
