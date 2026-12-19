//! Whether each connection a target writes, loads or reads its catalog through can hold models, sets only keys SQLBuild reads, and takes its `load_method`; with no targets, whether the top-level connection sets only keys SQLBuild reads.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_config::effective::main::effective_connection::effective_connection;
use sqlbuild_config::effective::main::warehouse_connection_problem::warehouse_connection_problem;
use sqlbuild_config::effective::models::WarehouseConnection;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::contracts::_helpers::connection_keys::{key_problem, kind_and_keys};
use crate::contracts::_helpers::connection_layers::connection_layers;
use crate::contracts::_helpers::effective_config::Key;
use crate::contracts::constants::PROJECT_SCHEMA_KEY;
use crate::contracts::main::resolve_effective_adapter_name::resolve_effective_adapter_name;
use crate::contracts::models::ConnectionRole;

/// Why one of `target`'s writer, catalog or loader connections can't hold models, or `None` when all can; with no `target`, why the top-level `[connection]` sets a key SQLBuild can't read.
pub fn target_connection_problem(
    (project_config, local_config): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    target: Option<(&str, &Bound<'_, PyAny>)>,
) -> PyResult<Option<String>> {
    let adapter: String = resolve_effective_adapter_name(project_config, local_config)?
        .str()?
        .to_string();
    let Some((target, resolved)) = target else {
        return project_connection_problem((project_config, local_config), &adapter);
    };
    for role in [
        ConnectionRole::Writer,
        ConnectionRole::Catalog,
        ConnectionRole::Loader,
    ] {
        let problem = role_connection_problem(
            (project_config, local_config),
            (target, resolved),
            (&adapter, role),
        )?;
        if problem.is_some() {
            return Ok(problem);
        }
    }
    Ok(None)
}

/// Why `target`'s connection for `role` can't hold models or sets a key an `adapter` connection can't take; `None` when the role has no connection of its own or it can.
fn role_connection_problem(
    (project_config, local_config): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    (target, resolved): (&str, &Bound<'_, PyAny>),
    (adapter, role): (&str, ConnectionRole),
) -> PyResult<Option<String>> {
    if let Some(field) = role.field()
        && native_field(resolved, field)?.is_none()
    {
        return Ok(None);
    }
    let (layers, _) = connection_layers((project_config, local_config), resolved, role)?;
    let name: Option<String> = layers
        .target
        .as_ref()
        .and_then(|(name, _)| name.as_ref().map(Key::text));
    let Ok(merged) = effective_connection(layers) else {
        return Ok(None);
    };
    let (kind, keys): (Option<String>, Vec<String>) = kind_and_keys(&merged)?;
    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
    let problem: Option<String> = warehouse_connection_problem(&WarehouseConnection {
        target,
        name: name.as_deref(),
        adapter,
        kind: kind.as_deref(),
        keys: &keys,
    });
    if problem.is_some() {
        return Ok(problem);
    }
    if let Some(problem) = key_problem(adapter, &keys) {
        return Ok(Some(match name {
            Some(name) => format!("connections.{name}: {problem}"),
            None => format!("the connection of target '{target}': {problem}"),
        }));
    }
    Ok(None)
}

/// Why the top-level `[connection]` of a project with no targets sets a key an `adapter` connection can't take; its `schema` is where models build, so it passes.
fn project_connection_problem(
    (project_config, local_config): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    adapter: &str,
) -> PyResult<Option<String>> {
    let no_target: Bound<'_, PyAny> = project_config.py().None().into_bound(project_config.py());
    let (layers, _) = connection_layers(
        (project_config, local_config),
        &no_target,
        ConnectionRole::Writer,
    )?;
    let Ok(merged) = effective_connection(layers) else {
        return Ok(None);
    };
    let (_, keys): (Option<String>, Vec<String>) = kind_and_keys(&merged)?;
    let keys: Vec<&str> = keys
        .iter()
        .map(String::as_str)
        .filter(|key| *key != PROJECT_SCHEMA_KEY)
        .collect();
    Ok(key_problem(adapter, &keys).map(|problem| format!("[connection]: {problem}")))
}
