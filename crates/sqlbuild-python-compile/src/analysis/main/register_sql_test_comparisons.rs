//! Register the sql test comparisons functions and classes.

use crate::analysis::_helpers::sql_test_comparisons::build_scenario_expected_comparison_sql;
use crate::analysis::_helpers::sql_test_comparisons::describe_missing_expected_columns;
use crate::analysis::_helpers::sql_test_comparisons::render_sql_test_comparison_segments;
use crate::analysis::_helpers::sql_test_comparisons::render_sql_test_comparison_sql;
use crate::analysis::_helpers::sql_test_comparisons::render_sql_test_difference_sample_sql;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the sql test comparisons functions and classes.
pub fn register_sql_test_comparisons(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(render_sql_test_comparison_sql, module)?,
            wrap_pyfunction!(render_sql_test_comparison_segments, module)?,
            wrap_pyfunction!(render_sql_test_difference_sample_sql, module)?,
            wrap_pyfunction!(describe_missing_expected_columns, module)?,
            wrap_pyfunction!(build_scenario_expected_comparison_sql, module)?,
        ],
    )?;
    Ok(())
}
