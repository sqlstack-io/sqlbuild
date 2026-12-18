//! Ensure schema.

use crate::native_host::constants::STATEMENT_RECORDER_MODULE;
use crate::native_host::models::Location;
use pyo3::prelude::Bound;
use pyo3::prelude::PyAny;
use pyo3::prelude::PyAnyMethods;
use pyo3::prelude::PyResult;
use pyo3::prelude::Python;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// Create `location`'s schema through the adapter's `ensure_schema`, so an adapter that checks first (Snowflake) creates only a missing one.
pub fn ensure_schema(
    adapter: &Bound<'_, PyAny>,
    connection: &Bound<'_, PyAny>,
    location: &Location,
) -> PyResult<()> {
    let py: Python<'_> = adapter.py();
    let recorder: Bound<'_, PyAny> = py
        .import(STATEMENT_RECORDER_MODULE)?
        .getattr("StatementRecorder")?
        .call0()?;
    let mut keywords: Vec<(&'static str, Bound<'_, PyAny>)> = location.keywords(py);
    keywords.push(("connection", connection.clone()));
    keywords.push(("statement_recorder", recorder));
    let _ = call_with(&native_field(adapter, "ensure_schema")?, &keywords)?;
    Ok(())
}
