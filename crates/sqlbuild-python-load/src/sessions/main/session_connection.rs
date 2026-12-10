//! A SQLBuild target's warehouse connection as the SQLLoad connection its loads write through.

use std::sync::Arc;

use pyo3::prelude::{Py, PyAny};
use sqlload::adapters::session::models::SessionConnection;
use sqlload::column_types::models::Warehouse;
use sqlload::project::models::LoadMethod;

use sqlbuild_load::warehouses::main::load_warehouse::load_warehouse;

use crate::sessions::models::PythonConnection;

/// The session connection for `adapter`'s warehouse, opening each session with `opener` and reading files where `load_method` (its connection's, as JSON) says; adapters SQLLoad can't load into and a `load_method` SQLLoad can't read fail.
pub fn session_connection(
    adapter: &str,
    database: Option<String>,
    (opener, description): (Py<PyAny>, String),
    load_method: Option<String>,
) -> Result<SessionConnection, String> {
    let (warehouse, motherduck): (Warehouse, bool) = load_warehouse(adapter)?;
    let load_method: Option<Box<LoadMethod>> = load_method
        .map(|method| {
            serde_json::from_str::<LoadMethod>(&method)
                .map(Box::new)
                .map_err(|error| format!("the {adapter} connection's load_method: {error}"))
        })
        .transpose()?;
    Ok(SessionConnection {
        warehouse,
        motherduck,
        database,
        caller: Arc::new(PythonConnection {
            opener,
            description,
        }),
        load_method,
    })
}
