//! Whether a resolved connection gives each connection its own empty in-memory database.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_config::command_connection::constants::DUCKDB_MEMORY_DATABASE;

use crate::records::main::fields::field::field as native_field;

/// Whether each connection from `config` opens its own empty database, as SQLite `:memory:` does.
pub fn private_memory_database(
    adapter: &Bound<'_, PyAny>,
    config: &Bound<'_, PyAny>,
) -> PyResult<bool> {
    let Some(key) =
        native_field(adapter, "local_database_path_key")?.extract::<Option<String>>()?
    else {
        return Ok(false);
    };
    Ok(match config.cast::<PyDict>()?.get_item(&key)? {
        None => true,
        Some(value) => value
            .extract::<String>()
            .is_ok_and(|path| path == DUCKDB_MEMORY_DATABASE),
    })
}
