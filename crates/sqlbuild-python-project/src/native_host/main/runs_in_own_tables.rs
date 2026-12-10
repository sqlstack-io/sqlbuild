//! Whether a run records in the runs table of SQLBuild's own-tables location: the adapter keeps one, and the run writes no relation.

use crate::native_host::_helpers::run_locations::written_schemas;
use crate::native_host::_helpers::runs_state::CREATE_TABLE_METHOD;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// True when `adapter` keeps a runs table and `pipeline` writes no schema of its own, sources' aside when `loader_owns_sources`.
pub fn runs_in_own_tables(
    command: &str,
    (adapter, pipeline): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    loader_owns_sources: bool,
) -> PyResult<bool> {
    if !adapter.hasattr(CREATE_TABLE_METHOD)? {
        return Ok(false);
    }
    Ok(written_schemas(
        command,
        (&native_field(pipeline, "plan_output")?, loader_owns_sources),
    )?
    .is_empty())
}
