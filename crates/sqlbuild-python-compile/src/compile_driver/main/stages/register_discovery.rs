//! Register the discovery functions and classes.

use crate::compile_driver::_helpers::stages::discovery::build_discovered_project_inputs;
use crate::compile_driver::main::stages::discover_project_inputs::discover_project_inputs;
use crate::compile_driver::models::DiscoveryRequest;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyModule, PyModuleMethods, PyResult, Python};
use pyo3::types::PyDict;
use pyo3::{pyfunction, wrap_pyfunction};
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_front::discovery::models::SecretPolicy;

/// Load all raw project inputs from disk before semantic resolution.
#[pyfunction]
#[pyo3(name = "discover_project_inputs", signature = (**options))]
fn discover_project_inputs_keywords<'py>(
    py: Python<'py>,
    options: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let arguments: KeywordArguments<'py> = KeywordArguments::read(
        py,
        "discover_project_inputs",
        options,
        (
            &["project_dir"],
            &[
                "sql_analysis_enabled_override",
                "extract_output_column_locations",
                "secret_policy",
            ],
        ),
    )?;
    let request: DiscoveryRequest = DiscoveryRequest {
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
    module.add_function(wrap_pyfunction!(discover_project_inputs_keywords, module)?)?;
    module.add_function(wrap_pyfunction!(build_discovered_project_inputs, module)?)
}
