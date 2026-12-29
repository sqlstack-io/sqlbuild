//! A SQLBuild target's warehouse connection as the SQLLoad connection its loads write through.

use std::sync::Arc;

use pyo3::prelude::{Py, PyAny};
use sqlload::adapters::session::models::{Primitive, SessionConnection};
use sqlload::column_types::models::Warehouse;

use sqlbuild_load::warehouses::main::load_warehouse::load_warehouse;

use crate::sessions::models::{PythonConnection, SessionCloses};

/// The session connection for `adapter`'s warehouse, opening each session with `opener`, whose sessions implement the calls `supports` names and keep their closes in `closes` for the load to join, with `options` (the connection's SQLLoad keys, as a JSON object), which SQLLoad parses when it connects; adapters SQLLoad can't load into and unknown calls fail.
pub fn session_connection(
    adapter: &str,
    database: Option<String>,
    (opener, description, supports): (Py<PyAny>, String, Vec<String>),
    (options, closes): (Option<String>, &SessionCloses),
) -> Result<SessionConnection, String> {
    let (warehouse, motherduck): (Warehouse, bool) = load_warehouse(adapter)?;
    let options: serde_json::Map<String, serde_json::Value> = options
        .map(|text| serde_json::from_str(&text))
        .transpose()
        .map_err(|error| format!("the {adapter} connection's SQLLoad options: {error}"))?
        .unwrap_or_default();
    Ok(SessionConnection {
        warehouse,
        motherduck,
        database,
        caller: Arc::new(PythonConnection {
            opener,
            description,
            supports: supports
                .iter()
                .map(|name| primitive(name))
                .collect::<Result<Vec<Primitive>, String>>()?,
            closes: closes.clone(),
        }),
        options,
    })
}

/// The call a load session declares by `name`, under the name the pinned SQLLoad gives it.
fn primitive(name: &str) -> Result<Primitive, String> {
    serde_json::from_value(serde_json::Value::from(name))
        .map_err(|_| format!("a load session declares an unknown call {name:?}"))
}
