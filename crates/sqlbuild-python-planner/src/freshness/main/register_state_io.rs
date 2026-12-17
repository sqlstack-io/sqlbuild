//! Register the state io functions and classes.

use crate::freshness::_helpers::state_io::build_source_freshness_create_table_sql;
use crate::freshness::_helpers::state_io::build_source_freshness_read_latest_sql;
use crate::freshness::_helpers::state_io::read_latest_source_freshness;
use crate::freshness::_helpers::state_io::write_source_freshness_records;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;

/// Append source freshness rows, creating the table once if needed.
#[pyo3::pyfunction]
#[pyo3(name = "write_source_freshness_records", signature = (**options))]
fn write_source_freshness_records_keywords<'py>(
    py: pyo3::Python<'py>,
    options: Option<pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> pyo3::PyResult<()> {
    let arguments: sqlbuild_python_base::boundary::models::KeywordArguments<'py> =
        sqlbuild_python_base::boundary::models::KeywordArguments::read(
            py,
            "write_source_freshness_records",
            options,
            (
                &[
                    "connection",
                    "execute",
                    "database",
                    "schema",
                    "records",
                    "renderers",
                ],
                &[],
            ),
        )?;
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
    module.add_function(wrap_pyfunction!(
        write_source_freshness_records_keywords,
        module
    )?)?;
    Ok(())
}
