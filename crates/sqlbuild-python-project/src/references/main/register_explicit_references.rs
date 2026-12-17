//! Register the explicit references functions and classes.

use crate::references::_helpers::explicit_references::explicit_reference_report;
use crate::references::main::hard_coded_relation_remedy::hard_coded_relation_remedy;
use crate::references::main::old_name_reference_message::old_name_reference_message;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the explicit references functions and classes.
pub fn register_explicit_references(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            explicit_reference_report,
            hard_coded_relation_remedy,
            old_name_reference_message
        ]
    );
    Ok(())
}
