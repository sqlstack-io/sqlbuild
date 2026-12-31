//! Validate, fingerprint and analyze SQL queries for the Python compiler.

use pyo3::prelude::{PyResult, Python};
use pyo3::pyfunction;

use sqlbuild_python_base::boundary::main::value_error::value_error;
use sqlbuild_python_base::types::CompilerDetach;

#[pyfunction]
pub(crate) fn query_fingerprint(py: Python<'_>, sql: &str, dialect: &str) -> PyResult<String> {
    py.compiler_detach(|| {
        sqlbuild_analysis::sql_tokens::main::query_fingerprint::query_fingerprint(sql, dialect)
    })
    .map_err(value_error)
}

/// Whether `dialect` reserves `word`, so a relation it names must be quoted.
#[pyfunction]
pub(crate) fn reserves_relation_name(dialect: &str, word: &str) -> bool {
    sqlbuild_analysis::sql_tokens::main::reserves_relation_name::reserves_relation_name(
        dialect, word,
    )
}

/// `sql` with `root` written in front of each relative file path it names, so DuckDB reads and writes them under the project.
#[pyfunction]
pub(crate) fn anchor_file_paths(sql: &str, root: &str) -> String {
    sqlbuild_analysis::file_paths::main::anchor_file_paths::anchor_file_paths(sql, root)
        .into_owned()
}
