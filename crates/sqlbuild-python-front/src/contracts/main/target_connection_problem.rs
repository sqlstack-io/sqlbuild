//! Whether each connection a target writes, loads or reads its catalog through can hold models, sets only keys SQLBuild reads, and takes its `load_method`.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyString, PyStringMethods};
use sqlbuild_config::effective::constants::CONNECTION_KIND_KEY;
use sqlbuild_config::effective::main::effective_connection::effective_connection;
use sqlbuild_config::effective::main::warehouse_connection_problem::warehouse_connection_problem;
use sqlbuild_config::effective::models::WarehouseConnection;
use sqlbuild_load::connection_keys::main::connection_key_problem::connection_key_problem;
use sqlbuild_load::session_options::main::load_method_problem::load_method_problem;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::contracts::_helpers::connection_layers::connection_layers;
use crate::contracts::_helpers::effective_config::{Key, Pairs};
use crate::contracts::main::resolve_effective_adapter_name::resolve_effective_adapter_name;
use crate::contracts::models::ConnectionRole;

/// Why one of `target`'s writer, catalog or loader connections can't hold models, or `None` when all can.
pub fn target_connection_problem(
    (project_config, local_config): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    (target, resolved): (&str, &Bound<'_, PyAny>),
) -> PyResult<Option<String>> {
    let adapter: String = resolve_effective_adapter_name(project_config, local_config)?
        .str()?
        .to_string();
    for role in [
        ConnectionRole::Writer,
        ConnectionRole::Catalog,
        ConnectionRole::Loader,
    ] {
        if let Some(field) = role.field()
            && native_field(resolved, field)?.is_none()
        {
            continue;
        }
        let (layers, _) = connection_layers((project_config, local_config), resolved, role)?;
        let name: Option<String> = layers
            .target
            .as_ref()
            .and_then(|(name, _)| name.as_ref().map(Key::text));
        let Ok(merged) = effective_connection(layers) else {
            continue;
        };
        let (kind, keys): (Option<String>, Vec<String>) = kind_and_keys(&merged)?;
        let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
        let problem: Option<String> = warehouse_connection_problem(&WarehouseConnection {
            target,
            name: name.as_deref(),
            adapter: &adapter,
            kind: kind.as_deref(),
            keys: &keys,
        });
        if problem.is_some() {
            return Ok(problem);
        }
        if let Some(problem) = key_problem(&adapter, &keys) {
            return Ok(Some(match name {
                Some(name) => format!("connections.{name}: {problem}"),
                None => format!("the connection of target '{target}': {problem}"),
            }));
        }
    }
    Ok(None)
}

/// Why an `adapter` connection setting `keys` can't take its `load_method`, else the first key SQLBuild can't read.
fn key_problem(adapter: &str, keys: &[&str]) -> Option<String> {
    load_method_problem(adapter, keys).or_else(|| connection_key_problem(adapter, keys))
}

/// The merged connection's `kind` as text, when it sets one, and every key it sets.
fn kind_and_keys(merged: &Pairs<'_>) -> PyResult<(Option<String>, Vec<String>)> {
    let mut kind: Option<String> = None;
    let mut keys: Vec<String> = Vec::with_capacity(merged.len());
    for (key, value) in merged {
        let key: String = key.text();
        if key == CONNECTION_KIND_KEY {
            kind = Some(match value.cast::<PyString>() {
                Ok(text) => text.to_string_lossy().into_owned(),
                Err(_) => value.repr()?.to_string(),
            });
        }
        keys.push(key);
    }
    Ok((kind, keys))
}
