//! Register the fixture columns functions and classes.

use crate::analysis_session::_helpers::fixture_columns::fixture_inference_count;
use crate::analysis_session::_helpers::fixture_columns::infer_fixture_column_facts_keywords_entry;
use crate::analysis_session::_helpers::stage_functions::dynamic_contract_proofs_entry;
use crate::analysis_session::_helpers::stage_functions::expression_source_shapes_entry;
use crate::analysis_session::_helpers::stage_functions::infer_native_query_columns_keywords_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the fixture columns functions and classes.
pub fn register_fixture_columns(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            dynamic_contract_proofs_entry,
            expression_source_shapes_entry,
            infer_fixture_column_facts_keywords_entry,
            infer_native_query_columns_keywords_entry,
            fixture_inference_count
        ]
    );
    Ok(())
}
