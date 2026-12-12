//! The schema a `preserve` target keeps asset and check results in.

use crate::compile_driver::_helpers::setup::expanded_loader_namespace::expanded_loader_namespace;
use crate::compile_driver::_helpers::setup::model_free_locations::kept_schema;
use crate::compile_driver::_helpers::setup::targets::planner_error;
use pyo3::exceptions::PyException;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_analysis::assembly::target_checks::constants::PRESERVED_NODE_RESULTS_CODE;
use sqlbuild_analysis::assembly::target_checks::errors::TargetError;
use sqlbuild_analysis::assembly::target_checks::main::target_error_message::target_error_message;
use sqlbuild_core::text::main::python_strip::python_strip;
use sqlbuild_python_base::boundary::main::optional_text::optional_text;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// The discovered inputs' Python node functions, each kind of which keeps node results.
const PYTHON_NODE_FIELDS: [&str; 3] = ["loader_functions", "asset_functions", "check_functions"];
/// The Python node kinds whose results go to the target's `default_schema`; loaders' go to `loader_schema`.
const DEFAULT_SCHEMA_NODE_FIELDS: [&str; 2] = ["asset_functions", "check_functions"];
/// The Python node kind whose results go to the target's `loader_schema`.
const LOADER_NODE_FIELDS: [&str; 1] = ["loader_functions"];

/// Raise when a `preserve` target has assets or checks without a usable `default_schema`, or loaders without a `loader_schema`, after `effective_vars`.
pub(crate) fn require_node_results_schema(
    discovered: &Bound<'_, PyAny>,
    (target_name, target_config): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    effective_vars: &Bound<'_, PyAny>,
) -> PyResult<()> {
    let target: String = target_name.extract()?;
    for (field, fields, error, kinds) in [
        (
            "default_schema",
            &DEFAULT_SCHEMA_NODE_FIELDS[..],
            TargetError::PreservedNodeResults(target.clone()),
            "asset and check",
        ),
        (
            "loader_schema",
            &LOADER_NODE_FIELDS[..],
            TargetError::PreservedLoaderResults(target.clone()),
            "loader",
        ),
    ] {
        let schema: Option<String> = resolved_target_schema(target_config, field, effective_vars)?;
        if kept_schema(schema.as_deref()).is_some() || node_count(discovered, fields)? == 0 {
            continue;
        }
        return Err(planner_error(
            discovered.py(),
            target_error_message(&error),
            PRESERVED_NODE_RESULTS_CODE,
            Some(format!(
                "to keep {kinds} results in a schema, set this in sqlbuild_project.toml:\n            \
                 [targets.{target}]\n            \
                 {field} = \"my_schema\""
            )),
        ));
    }
    Ok(())
}

/// The target's schema `field` as runtime resolves it: vars expanded, `None` when it cannot resolve outside a model.
pub(crate) fn resolved_target_schema(
    target_config: &Bound<'_, PyAny>,
    field: &str,
    effective_vars: &Bound<'_, PyAny>,
) -> PyResult<Option<String>> {
    let Some(schema) = optional_text(&native_field(target_config, field)?)? else {
        return Ok(None);
    };
    let py = target_config.py();
    let namespace: Bound<'_, PyDict> = PyDict::new(py);
    namespace.set_item("schema", python_strip(&schema))?;
    match expanded_loader_namespace(namespace.as_any(), effective_vars) {
        Ok(expanded) => {
            let schema: Bound<'_, PyAny> = expanded.get_item("schema")?;
            Ok((!schema.is_none())
                .then(|| schema.str()?.extract())
                .transpose()?)
        }
        Err(error) if error.is_instance_of::<PyException>(py) => Ok(None),
        Err(error) => Err(error),
    }
}

/// How many loaders, assets and checks the project declares in Python.
pub(crate) fn python_node_count(discovered: &Bound<'_, PyAny>) -> PyResult<usize> {
    node_count(discovered, &PYTHON_NODE_FIELDS)
}

/// How many Python nodes of the kinds `fields` names the project declares.
fn node_count(discovered: &Bound<'_, PyAny>, fields: &[&str]) -> PyResult<usize> {
    fields
        .iter()
        .map(|field| native_field(discovered, field)?.len())
        .sum()
}
