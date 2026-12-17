//! Register the oracle functions and classes.

use crate::analysis_session::_helpers::oracle::_oracle_cte_fact_recovery;
use crate::analysis_session::_helpers::oracle::_oracle_names_set_operation;
use crate::analysis_session::_helpers::outcome_objects::session_outcome_analysis_keywords_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the oracle functions and classes.
pub fn register_oracle(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            session_outcome_analysis_keywords_entry,
            _oracle_cte_fact_recovery,
            _oracle_names_set_operation
        ]
    );
    Ok(())
}
