//! Whether a DuckDB or MotherDuck connection keeps the relative file paths of its SQL as written.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_config::command_connection::constants::{
    CONNECTION_SOURCE_KEY, DBT_PROFILE_CONNECTION_SOURCE, DUCKDB_SETTINGS_KEY,
    FILE_SEARCH_PATH_SETTING,
};

/// Whether `connection`'s DuckDB `settings` set `file_search_path`, so DuckDB searches its folders for relative file paths and SQLBuild leaves them as written; a connection still naming its dbt profile, as `sqb compile` reads it before the profile is merged, may set it there, so it counts as keeping them.
pub fn keeps_relative_file_paths(connection: &Bound<'_, PyAny>) -> PyResult<bool> {
    let Ok(connection) = connection.cast::<PyDict>() else {
        return Ok(false);
    };
    if let Some(source) = connection.get_item(CONNECTION_SOURCE_KEY)?
        && source.eq(DBT_PROFILE_CONNECTION_SOURCE)?
    {
        return Ok(true);
    }
    let Some(settings) = connection.get_item(DUCKDB_SETTINGS_KEY)? else {
        return Ok(false);
    };
    match settings.cast::<PyDict>() {
        Ok(settings) => settings.contains(FILE_SEARCH_PATH_SETTING),
        Err(_) => Ok(false),
    }
}
