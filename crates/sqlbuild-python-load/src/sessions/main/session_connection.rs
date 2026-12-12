//! A SQLBuild target's warehouse connection as the SQLLoad connection its loads write through.

use std::sync::Arc;

use pyo3::prelude::{Py, PyAny};
use sqlload::adapters::session::models::{Primitive, SessionConnection};
use sqlload::column_types::models::Warehouse;

use sqlbuild_load::warehouses::main::load_warehouse::load_warehouse;

use crate::sessions::models::PythonConnection;

/// The session connection for `adapter`'s warehouse, opening each session with `opener`, whose sessions implement the calls `supports` names, with `options` (the connection's SQLLoad keys, as a JSON object), which SQLLoad parses when it connects; adapters SQLLoad can't load into and unknown calls fail.
pub fn session_connection(
    adapter: &str,
    database: Option<String>,
    (opener, description, supports): (Py<PyAny>, String, Vec<String>),
    options: Option<String>,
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
        }),
        options,
    })
}

/// The call a load session declares by `name`, as its method is named.
fn primitive(name: &str) -> Result<Primitive, String> {
    match name {
        "copy_in" => Ok(Primitive::CopyIn),
        "write_rows" => Ok(Primitive::WriteRows),
        "execute_bound" => Ok(Primitive::ExecuteBound),
        "load_parquet" => Ok(Primitive::LoadParquet),
        "query_named" => Ok(Primitive::NamedRows),
        "volume_files" => Ok(Primitive::VolumeFiles),
        "bigquery_api" => Ok(Primitive::BigQueryApi),
        other => Err(format!("a load session declares an unknown call {other:?}")),
    }
}
