//! Register the results functions and classes.

use crate::rules::main::checking::format_rules_result::format_rules_result;
use crate::rules::main::checking::format_skipped_type_proof_rules::format_skipped_type_proof_rules;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the results functions and classes.
pub fn register_results(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [format_rules_result, format_skipped_type_proof_rules]
    );
    Ok(())
}
