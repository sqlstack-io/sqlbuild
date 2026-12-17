//! Register the state io functions and classes.

use crate::freshness::_helpers::state_io::build_source_freshness_create_table_sql;
use crate::freshness::_helpers::state_io::build_source_freshness_read_latest_sql;
use crate::freshness::_helpers::state_io::read_latest_source_freshness;
use crate::freshness::_helpers::state_io::write_source_freshness_records;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::python_entry;

const WRITE_SOURCE_FRESHNESS_RECORDS_OPTIONS: (&[&str], &[&str]) = (
    &[
        "connection",
        "execute",
        "database",
        "schema",
        "records",
        "renderers",
    ],
    &[],
);

/// Append source freshness rows, creating the table once if needed.
#[python_entry("write_source_freshness_records", keywords = WRITE_SOURCE_FRESHNESS_RECORDS_OPTIONS)]
fn write_source_freshness_records_keywords<'py>(
    arguments: KeywordArguments<'py>,
) -> pyo3::PyResult<()> {
    write_source_freshness_records(
        (
            &arguments.value("connection")?,
            &arguments.value("execute")?,
        ),
        (&arguments.value("database")?, &arguments.value("schema")?),
        &arguments.value("records")?,
        &arguments.value("renderers")?,
    )
}

/// Register the state io functions and classes.
pub fn register_state_io(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(
        build_source_freshness_read_latest_sql,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        build_source_freshness_create_table_sql,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(read_latest_source_freshness, module)?)?;
    Ok(())
}
