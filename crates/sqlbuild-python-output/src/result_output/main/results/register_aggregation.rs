//! Register the aggregation functions and classes.

use crate::result_output::_helpers::results::aggregation::aggregate_build_result;
use crate::result_output::_helpers::results::documents::format_audit_execution_json;
use crate::result_output::_helpers::results::documents::format_build_execution_json_keywords_entry;
use crate::result_output::_helpers::results::documents::format_degradable_build_execution_json_entry;
use crate::result_output::_helpers::results::documents::format_scenario_execution_json;
use crate::result_output::_helpers::results::documents::format_test_execution_json;
use crate::result_output::main::results::format_clone_execution_json::format_clone_execution_json_entry;
use crate::result_output::main::results::format_seed_execution_json::format_seed_execution_json;
use crate::result_output::main::results::write_execution_json_output::write_execution_json_output;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the aggregation functions and classes.
pub fn register_aggregation(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            format_audit_execution_json,
            format_build_execution_json_keywords_entry,
            format_clone_execution_json_entry,
            format_degradable_build_execution_json_entry,
            format_scenario_execution_json,
            format_seed_execution_json,
            format_test_execution_json,
            write_execution_json_output,
            aggregate_build_result
        ]
    );
    Ok(())
}
