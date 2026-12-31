//! Register the discovery functions and classes.

use crate::compile_driver::_helpers::stages::discovery::build_discovered_project_inputs;
use crate::compile_driver::constants::DISCOVER_PROJECT_INPUTS_OPTIONS;
use crate::compile_driver::main::stages::discover_project_inputs::discover_project_inputs;
use crate::compile_driver::models::DiscoveryRequest;
use dagnet_python::bindings::models::KeywordArguments;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::python_entry;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;
use sqlbuild_python_front::discovery::models::SecretPolicy;

/// Load all raw project inputs from disk before semantic resolution.
#[python_entry("discover_project_inputs", keywords = DISCOVER_PROJECT_INPUTS_OPTIONS)]
fn discover_project_inputs_keywords<'py>(
    py: pyo3::Python<'py>,
    arguments: KeywordArguments<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    let request: DiscoveryRequest = DiscoveryRequest {
        include_node_identities: true,
        project_dir: arguments.value("project_dir")?.extract()?,
        sql_analysis_enabled_override: {
            let value: Bound<'py, PyAny> = arguments.value("sql_analysis_enabled_override")?;
            if value.is_none() {
                None
            } else {
                Some(value.is_truthy()?)
            }
        },
        extract_output_column_locations: !arguments.passed("extract_output_column_locations")?
            || arguments.flag("extract_output_column_locations")?,
        secret_policy: if arguments.passed("secret_policy")? {
            SecretPolicy::parse(&arguments.value("secret_policy")?.extract::<String>()?)?
        } else {
            SecretPolicy::Require
        },
    };
    discover_project_inputs(py, &request)
}

/// Register the discovery functions and classes.
pub fn register_discovery(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(build_discovered_project_inputs, module)?],
    )?;
    Ok(())
}
