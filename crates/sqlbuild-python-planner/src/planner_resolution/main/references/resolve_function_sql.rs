//! Resolve function sql.

use crate::planner_resolution::models::Resolution;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::PyString;
use sqlbuild_python_base::native_host::models::Dialect;
use sqlbuild_python_base::python_entry;
use sqlbuild_python_project::resource_views::main::function_reads::body_sql::body_sql;

const RESOLVE_FUNCTION_SQL_OPTIONS: (&[&str], &[&str]) = (
    &[
        "dialect",
        "function",
        "model_locations",
        "seed_locations",
        "function_locations",
        "source_map",
        "source_warehouse_columns",
        "star_exclude_keyword",
    ],
    &[],
);

#[python_entry("resolve_function_sql", keywords = RESOLVE_FUNCTION_SQL_OPTIONS)]
pub fn resolve_function_sql<'py>(
    (dialect, function): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (model_locations, seed_locations, function_locations): (
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
    ),
    (source_map, source_warehouse_columns, _star_exclude_keyword): (
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
    ),
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = dialect.py();
    let resolution = Resolution {
        dialect: Dialect::passed(dialect.clone())?,
        external: py.None().into_bound(py),
        source_map: source_map.clone(),
        source_warehouse_columns: source_warehouse_columns.clone(),
        model_locations: model_locations.clone(),
        seed_locations: seed_locations.clone(),
        function_locations: function_locations.clone(),
    };
    let function = function.clone();
    let name: String =
        sqlbuild_python_project::resource_views::main::function_reads::name::name(&function)?
            .extract()?;
    let sql: String = resolution.unbounded(body_sql(&function)?, &format!("Function '{name}'"))?;
    Ok(PyString::new(py, &sql).into_any())
}
