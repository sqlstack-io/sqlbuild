//! Register the exception types functions and classes.

use crate::freshness::_helpers::exception_types::SourceFreshnessInputError;
use crate::freshness::_helpers::exception_types::SourceFreshnessObservationError;
use crate::freshness::_helpers::state_io::build_source_freshness_create_table_sql;
use crate::freshness::_helpers::state_io::build_source_freshness_read_latest_sql;
use crate::freshness::_helpers::state_io::read_latest_source_freshness;
use crate::freshness::_helpers::state_io::write_source_freshness_records_entry;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the exception types functions and classes.
pub fn register_exception_types(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(build_source_freshness_create_table_sql, module)?,
            wrap_pyfunction!(build_source_freshness_read_latest_sql, module)?,
            wrap_pyfunction!(read_latest_source_freshness, module)?,
            wrap_pyfunction!(write_source_freshness_records_entry, module)?,
        ],
    )?;
    let py = module.py();
    module.add(
        "SourceFreshnessInputError",
        py.get_type::<SourceFreshnessInputError>(),
    )?;
    module.add(
        "SourceFreshnessObservationError",
        py.get_type::<SourceFreshnessObservationError>(),
    )
}
