//! Register the stage functions functions and classes.

use crate::analysis_session::_helpers::stage_functions::or_empty;
use crate::analysis_session::main::infer_native_query_columns::infer_native_query_columns;
use pyo3::prelude::{Bound, PyAny, PyResult};
use pyo3::types::{PyDict, PyTuple};
use sqlbuild_python_base::boundary::models::Request;
use sqlbuild_python_base::python_entry;

/// Each query's columns as `NativeQueryColumns`; a native internal failure raises.
#[python_entry("infer_native_query_columns", request)]
fn infer_native_query_columns_keywords<'py>(
    request: Request<'_, 'py>,
) -> PyResult<Bound<'py, PyTuple>> {
    let empty: Bound<'py, PyAny> = PyDict::new(request.py()).into_any();
    let types: Bound<'py, PyAny> = or_empty(request.optional("column_types_by_table")?, &empty)?;
    let nullability: Bound<'py, PyAny> =
        or_empty(request.optional("column_nullability_by_table")?, &empty)?;
    infer_native_query_columns(
        &request.get("queries")?,
        &request.get("profile")?,
        (&types, &nullability),
    )
}
