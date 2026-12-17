//! Register the stage functions functions and classes.

use crate::analysis_session::_helpers::stage_functions::expression_source_shapes;
use crate::analysis_session::_helpers::stage_functions::infer_native_query_column_rows;
use crate::analysis_session::_helpers::stage_functions::or_empty;
use crate::analysis_session::_helpers::stage_functions::prove_native_dynamic_contracts;
use crate::analysis_session::main::infer_native_query_columns::infer_native_query_columns;
use pyo3::prelude::{Bound, PyAny, PyModule, PyModuleMethods, PyResult};
use pyo3::pyfunction;
use pyo3::types::{PyDict, PyTuple};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::boundary::models::Request;

/// Register the stage functions functions and classes.
pub fn register_stage_functions(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(infer_native_query_column_rows, module)?)?;
    module.add_function(wrap_pyfunction!(
        infer_native_query_columns_keywords,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        infer_native_expression_source_shapes,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(prove_native_dynamic_contracts, module)?)?;
    Ok(())
}

/// Each query's columns as `NativeQueryColumns`; a native internal failure raises.
#[pyfunction]
#[pyo3(name = "infer_native_query_columns", signature = (**request))]
fn infer_native_query_columns_keywords<'py>(
    request: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyTuple>> {
    let request = Request::new("infer_native_query_columns", request)?;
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

/// One shape per expression, cached on the profile's binding catalog; a failure raises.
#[pyfunction]
#[pyo3(signature = (**request))]
fn infer_native_expression_source_shapes<'py>(
    request: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyTuple>> {
    let request = Request::new("infer_native_expression_source_shapes", request)?;
    expression_source_shapes(&request.get("expressions")?, &request.get("profile")?)
}
