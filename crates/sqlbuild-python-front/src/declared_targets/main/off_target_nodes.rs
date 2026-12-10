//! The Python nodes of a graph that do not exist on a command's target.

use std::collections::HashMap;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::declared_targets::main::off_target::off_target;

/// Each node of `graph` whose `targets` leaves out `target`, with those targets.
pub fn off_target_nodes(
    graph: &Bound<'_, PyAny>,
    target: Option<&str>,
) -> PyResult<HashMap<String, Vec<String>>> {
    let mut declared: Vec<(String, Vec<String>)> = Vec::new();
    for node in native_field(graph, "nodes")?.try_iter()? {
        let node: Bound<'_, PyAny> = node?;
        declared.push((
            native_field(&node, "name")?.extract()?,
            native_field(&node, "targets")?.extract()?,
        ));
    }
    Ok(declared
        .into_iter()
        .filter(|(_, targets)| off_target(targets, target))
        .collect())
}
