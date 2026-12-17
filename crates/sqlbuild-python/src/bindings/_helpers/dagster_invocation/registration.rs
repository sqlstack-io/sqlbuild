//! Register Dagster invocation assembly and event planning.

use pyo3::prelude::{Bound, PyModule, PyResult};

use crate::bindings::_helpers::dagster_invocation::arguments;
use crate::bindings::_helpers::dagster_invocation::failures;
use crate::bindings::_helpers::dagster_invocation::results;
use crate::bindings::_helpers::dagster_invocation::translator;
use sqlbuild_python_base::add_functions;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            arguments::dagster_cli_arguments,
            arguments::dagster_selector_log_lines,
            results::dagster_payload_results,
            results::dagster_integration_results,
            results::dagster_selected_asset_results,
            results::dagster_execution_payload,
            failures::dagster_failure,
            failures::dagster_live_failure,
            translator::dagster_default_asset_key_path,
            translator::dagster_default_group_name,
            translator::dagster_default_tags,
            translator::dagster_default_metadata,
            translator::dagster_default_description,
            translator::dagster_default_check_name,
            translator::dagster_default_check_metadata
        ]
    );
    Ok(())
}
