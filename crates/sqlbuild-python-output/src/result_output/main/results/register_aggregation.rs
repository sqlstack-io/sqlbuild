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
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the aggregation functions and classes.
pub fn register_aggregation(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(format_audit_execution_json, module)?,
            wrap_pyfunction!(format_build_execution_json_keywords_entry, module)?,
            wrap_pyfunction!(format_clone_execution_json_entry, module)?,
            wrap_pyfunction!(format_degradable_build_execution_json_entry, module)?,
            wrap_pyfunction!(format_scenario_execution_json, module)?,
            wrap_pyfunction!(format_seed_execution_json, module)?,
            wrap_pyfunction!(format_test_execution_json, module)?,
            wrap_pyfunction!(write_execution_json_output, module)?,
            wrap_pyfunction!(aggregate_build_result, module)?,
        ],
    )?;
    Ok(())
}
