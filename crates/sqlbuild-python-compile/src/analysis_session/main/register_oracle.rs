//! Register the oracle functions and classes.

use crate::analysis_session::_helpers::oracle::_oracle_cte_fact_recovery;
use crate::analysis_session::_helpers::oracle::_oracle_names_set_operation;
use crate::analysis_session::_helpers::outcome_objects::session_outcome_analysis_keywords_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the oracle functions and classes.
pub fn register_oracle(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(session_outcome_analysis_keywords_entry, module)?,
            wrap_pyfunction!(_oracle_cte_fact_recovery, module)?,
            wrap_pyfunction!(_oracle_names_set_operation, module)?,
        ],
    )?;
    Ok(())
}
