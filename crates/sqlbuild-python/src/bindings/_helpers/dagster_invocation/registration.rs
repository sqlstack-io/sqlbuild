//! Register Dagster invocation assembly and event planning.

use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;

use crate::bindings::_helpers::dagster_invocation::arguments;
use crate::bindings::_helpers::dagster_invocation::failures;
use crate::bindings::_helpers::dagster_invocation::results;
use crate::bindings::_helpers::dagster_invocation::translator;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(arguments::dagster_cli_arguments, module)?,
            wrap_pyfunction!(arguments::dagster_selector_log_lines, module)?,
            wrap_pyfunction!(results::dagster_payload_results, module)?,
            wrap_pyfunction!(results::dagster_integration_results, module)?,
            wrap_pyfunction!(results::dagster_selected_asset_results, module)?,
            wrap_pyfunction!(results::dagster_execution_payload, module)?,
            wrap_pyfunction!(failures::dagster_failure, module)?,
            wrap_pyfunction!(failures::dagster_live_failure, module)?,
            wrap_pyfunction!(translator::dagster_default_asset_key_path, module)?,
            wrap_pyfunction!(translator::dagster_default_group_name, module)?,
            wrap_pyfunction!(translator::dagster_default_tags, module)?,
            wrap_pyfunction!(translator::dagster_default_metadata, module)?,
            wrap_pyfunction!(translator::dagster_default_description, module)?,
            wrap_pyfunction!(translator::dagster_default_check_name, module)?,
            wrap_pyfunction!(translator::dagster_default_check_metadata, module)?,
        ],
    )?;
    Ok(())
}
