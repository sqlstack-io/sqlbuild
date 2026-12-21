//! What a model's sinks check reads: the header's sink entries, and whether a sink's connection is one SQLLoad signs in to.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_config::effective::constants::CONNECTION_KIND_KEY;
use sqlbuild_core::process_environment::main::environment_var_os::environment_var_os;
use sqlbuild_core::process_environment::main::state_project_dir::state_project_dir;
use sqlbuild_load::model_sinks::main::check_model_sink::check_model_sink;
use sqlbuild_load::model_sinks::main::duckdb_destination::duckdb_destination;
use sqlbuild_load::model_sinks::models::ModelSinkDeclaration;
use sqlbuild_load::warehouses::main::load_warehouse::load_warehouse;
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::ErrorId;
use sqlload::adapters::dispatch::main::dialect::sql_adapter::sql_adapter;
use sqlload::column_types::models::Warehouse;
use sqlload::loader::models::DestinationPlace;
use sqlload::project::constants::{FILES_CONNECTION_KINDS, WAREHOUSE_CONNECTION_KINDS};

use crate::compile_driver::_helpers::source_connections::{target_connection_roles, toml_value};
use crate::compile_driver::models::{
    ConnectionRoles, ProjectConfiguration, TargetSink, TargetSinks,
};
use crate::contracts::main::resolve_effective_adapter_name::resolve_effective_adapter_name;

/// The key a target's sink switches it off with, which SQLBuild reads and SQLLoad does not.
pub(crate) const SINK_ENABLED_KEY: &str = "enabled";
/// The MODEL header key listing a model's sinks, and the keys of an entry SQLBuild reads.
pub(crate) const MODEL_SINKS_KEY: &str = "sinks";
pub(crate) const SINK_TO_KEY: &str = "to";
pub(crate) const SINK_TARGETS_KEY: &str = "targets";
pub(crate) const SINK_TABLE_KEY: &str = "table";
/// The key of an entry saying whether its model's full refresh reloads the destination, which SQLBuild reads and SQLLoad does not.
pub(crate) const SINK_FULL_REFRESH_KEY: &str = "full_refresh";
/// The key of a sink's target table naming the connection SQLLoad signs in to.
pub(crate) const SINK_CONNECTION_KEY: &str = "connection";
/// The key of an entry naming the write strategy SQLLoad writes the sink's table with.
pub(crate) const SINK_WRITE_STRATEGY_KEY: &str = "write_strategy";
/// The key of an entry naming the cursor column a sink's table reads its destination's maximum of.
pub(crate) const SINK_CURSOR_COLUMN_KEY: &str = "cursor_column";
/// The key of an entry saying where a cursor's lookback counts back from, and the value counting from the time of the run.
pub(crate) const SINK_LOOKBACK_FROM_KEY: &str = "lookback_from";
pub(crate) const LOOKBACK_FROM_NOW: &str = "now";
/// The key of a DuckDB connection naming its database file.
pub(crate) const DUCKDB_DATABASE_KEY: &str = "database";
/// The variable naming the home directory a DuckDB file under `~` is in, and the path prefix naming it.
const HOME_VARIABLE: &str = "HOME";
const HOME_PREFIX: &str = "~";

/// The `sinks` a model file's header lists, each entry's keys, or none when it lists none or they aren't entries; the model's validation reports a malformed list.
pub(crate) fn header_sinks(model: &Bound<'_, PyAny>) -> PyResult<Vec<toml::Table>> {
    let values: Bound<'_, PyAny> = native_field(model, "header_values")?;
    let Ok(values) = values.cast::<PyDict>() else {
        return Ok(Vec::new());
    };
    let Some(sinks) = values.get_item(MODEL_SINKS_KEY)? else {
        return Ok(Vec::new());
    };
    let Some(toml::Value::Array(entries)) = toml_value(&sinks)? else {
        return Ok(Vec::new());
    };
    Ok(entries
        .into_iter()
        .filter_map(|entry| match entry {
            toml::Value::Table(entry) => Some(entry),
            _ => None,
        })
        .collect())
}

/// `model`'s sink entry `settings` without SQLBuild's keys, on no target yet, reading through `warehouse`, with the targets its `targets` lists; `None` when it names no sink.
pub(crate) fn sink_declaration(
    model: &str,
    mut settings: toml::Table,
    warehouse: (Warehouse, bool),
) -> Option<(ModelSinkDeclaration, Option<Vec<String>>)> {
    let Some(toml::Value::String(sink)) = settings.remove(SINK_TO_KEY) else {
        return None;
    };
    let listed: Option<Vec<String>> = listed_targets(settings.remove(SINK_TARGETS_KEY));
    settings.remove(SINK_FULL_REFRESH_KEY);
    let table: String = match settings.remove(SINK_TABLE_KEY) {
        Some(toml::Value::String(table)) => table,
        _ => model.to_owned(),
    };
    let declaration = ModelSinkDeclaration {
        model: model.to_owned(),
        sink,
        target: String::new(),
        target_keys: toml::Table::new(),
        table,
        settings,
        warehouse,
    };
    Some((declaration, listed))
}

/// The target names a sink entry's `targets` lists, `None` without one; the model's validation reports a malformed list.
pub(crate) fn listed_targets(value: Option<toml::Value>) -> Option<Vec<String>> {
    let mut names: Vec<String> = Vec::new();
    for name in value?.as_array()? {
        names.extend(name.as_str().map(str::to_owned));
    }
    Some(names)
}

/// Whether a sink entry's `settings` make SQLLoad read its destination's latest cursor value outside a reload: it sets `cursor_column`, unless its lookback counts back from now.
pub(crate) fn reads_destination_cursor(settings: &toml::Table) -> bool {
    settings.contains_key(SINK_CURSOR_COLUMN_KEY)
        && settings
            .get(SINK_LOOKBACK_FROM_KEY)
            .and_then(toml::Value::as_str)
            != Some(LOOKBACK_FROM_NOW)
}

/// Why the sink's connection can't be used: one of SQLBuild's own, one of a kind SQLLoad doesn't load into, or one the project doesn't define.
pub(crate) fn connection_problem(
    roles: &ConnectionRoles,
    settings: &toml::Table,
    (target, sink): (&str, &str),
) -> Option<String> {
    let name: &str = settings.get(SINK_CONNECTION_KEY)?.as_str()?;
    if let Some((_, sets_kind)) = roles.warehouses.iter().find(|(used, _)| used == name) {
        let why: &str = match sets_kind {
            true => {
                "is one of SQLBuild's own connections (a target's, catalog's, loader's or Recall's)"
            }
            false => "sets no kind",
        };
        return Some(format!(
            "connection '{name}' {why}; a sink delivers through a connection only SQLLoad signs \
             in to, defined under [connections.<name>] with the kind of its destination"
        ));
    }
    if let Some(source) = roles.sources.iter().find(|source| source.name == name) {
        let kind: &str = source
            .settings
            .get(CONNECTION_KIND_KEY)
            .and_then(toml::Value::as_str)
            .unwrap_or_default();
        if WAREHOUSE_CONNECTION_KINDS.contains(&kind) || FILES_CONNECTION_KINDS.contains(&kind) {
            return None;
        }
        return Some(format!(
            "connection '{name}' is a {kind} connection; a sink delivers into {} or writes files \
             to {}",
            WAREHOUSE_CONNECTION_KINDS.join(", "),
            FILES_CONNECTION_KINDS.join(", ")
        ));
    }
    Some(format!(
        "connection '{name}' is not defined; define [connections.{name}] with the kind of its \
         destination, or name another in [targets.{target}.sinks.{sink}]"
    ))
}

/// `existing` with `settings`, `[targets.<target>.sinks.<sink>]` as `file` sets it, overlaid: its `enabled` decides whether the sink is on, else setting SQLLoad keys switches it on, as a later file's target keys override an earlier one's.
pub(crate) fn overlay_sink(
    existing: Option<TargetSink>,
    mut settings: toml::Table,
    file: &'static str,
) -> TargetSink {
    let enabled: Option<bool> = settings
        .remove(SINK_ENABLED_KEY)
        .and_then(|value| value.as_bool());
    let mut existing: TargetSink = existing.unwrap_or(TargetSink {
        settings: toml::Table::new(),
        enabled: true,
        decided: file,
        file: file.to_owned(),
        connection_file: file,
    });
    if !settings.is_empty() {
        existing.file = match existing.settings.is_empty() || existing.file == file {
            true => file.to_owned(),
            false => format!("{} and {file}", existing.file),
        };
        if enabled.is_none() {
            existing.enabled = true;
            existing.decided = file;
        }
    }
    if settings.contains_key(SINK_CONNECTION_KEY) {
        existing.connection_file = file;
    }
    existing.settings.extend(settings);
    if let Some(enabled) = enabled {
        existing.enabled = enabled;
        existing.decided = file;
    }
    existing
}

/// The project's source connections with `roles`' settings, as SQLLoad's `[connections]` reads them.
pub(crate) fn sink_connections(roles: &ConnectionRoles) -> toml::Table {
    let mut connections = toml::Table::new();
    for connection in &roles.sources {
        connections.insert(
            connection.name.clone(),
            toml::Value::Table(connection.settings.clone()),
        );
    }
    connections
}

/// Reject `sink`, a model's sink entry at `path`, on the first target in `targets` it delivers on, enabled there, whose connection or keys can't be used, else each target it delivers on with the table or folder SQLLoad resolves it to; `roles` caches each target's connections.
pub(crate) fn check_on_target(
    config: &ProjectConfiguration<'_, '_>,
    (sink, path, listed): (&ModelSinkDeclaration, &str, Option<&[String]>),
    (targets, roles): (
        &BTreeMap<String, TargetSinks>,
        &mut BTreeMap<String, ConnectionRoles>,
    ),
) -> PyResult<Vec<(String, DestinationPlace)>> {
    let mut delivered: Vec<(String, DestinationPlace)> = Vec::new();
    for (target, TargetSinks { sinks, .. }) in targets {
        if listed.is_some_and(|names| !names.contains(target)) {
            continue;
        }
        let Some(TargetSink {
            settings,
            enabled: true,
            file,
            connection_file,
            ..
        }) = sinks.get(&sink.sink)
        else {
            continue;
        };
        let fail = |file: &str, message: String| -> PyErr {
            new_error(
                config.project_dir.py(),
                ErrorId::CompileInput,
                &format!(
                    "{path}: model {} sink '{}' on target {target} ({file}): {message}",
                    sink.model, sink.sink
                ),
                (None, None),
            )
        };
        if !roles.contains_key(target) {
            roles.insert(
                target.clone(),
                target_connection_roles(config, Some(target))?,
            );
        }
        let target_roles: &ConnectionRoles = &roles[target];
        if let Some(problem) = connection_problem(target_roles, settings, (target, &sink.sink)) {
            return Err(fail(connection_file, problem));
        }
        let declaration = ModelSinkDeclaration {
            target: target.clone(),
            target_keys: settings.clone(),
            ..sink.clone()
        };
        let connections: toml::Table = sink_connections(target_roles);
        let places =
            check_model_sink(&connections, &declaration).map_err(|message| fail(file, message))?;
        let project_dir: PathBuf = state_project_dir(&config.project_dir.extract::<PathBuf>()?);
        let file_key: Option<String> = duckdb_file(&connections, &declaration, &project_dir);
        delivered.extend(places.into_iter().map(|found| {
            let place = match (found.place, &file_key) {
                (
                    DestinationPlace::Warehouse {
                        warehouse, table, ..
                    },
                    Some(file),
                ) => DestinationPlace::Warehouse {
                    connection: file.clone(),
                    warehouse,
                    table,
                },
                (place, _) => place,
            };
            (target.clone(), place)
        }));
    }
    Ok(delivered)
}

/// The DuckDB file `sink`'s connection in `connections` names, as two sinks claim it: two connections naming one file write one table there, so the file, not the connection, keys its places. A `database` under `~` is resolved from the home directory and a relative one from `project_dir`'s state directory, as the build resolves them, and `.` and `..` folded, so the key is the file's path inside the project, or its absolute path outside it; a templated `database` is compared as written.
fn duckdb_file(
    connections: &toml::Table,
    sink: &ModelSinkDeclaration,
    project_dir: &Path,
) -> Option<String> {
    let (name, false) = duckdb_destination(connections, sink)? else {
        return None;
    };
    let database: &str = connections.get(&name)?.get(DUCKDB_DATABASE_KEY)?.as_str()?;
    let named: PathBuf = match (
        database.strip_prefix(HOME_PREFIX),
        environment_var_os(HOME_VARIABLE),
    ) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => {
            PathBuf::from(home).join(rest.trim_start_matches('/'))
        }
        _ => PathBuf::from(database),
    };
    let mut file: PathBuf = PathBuf::new();
    for part in project_dir.join(named).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                file.pop();
            }
            other => file.push(other),
        }
    }
    let file: &Path = file.strip_prefix(project_dir).unwrap_or(&file);
    Some(file.to_string_lossy().into_owned())
}

/// Whether `left` and `right`, places SQLLoad resolves two sinks to, are one destination: one folder of one files connection, or one table of one warehouse connection (or DuckDB file) of one warehouse kind, its schema and name compared as the warehouse compares them.
pub(crate) fn one_destination(left: &DestinationPlace, right: &DestinationPlace) -> bool {
    match (left, right) {
        (
            DestinationPlace::Files { connection, folder },
            DestinationPlace::Files {
                connection: other_connection,
                folder: other_folder,
            },
        ) => connection == other_connection && folder == other_folder,
        (
            DestinationPlace::Warehouse {
                connection,
                warehouse,
                table,
            },
            DestinationPlace::Warehouse {
                connection: other_connection,
                warehouse: other_warehouse,
                table: other,
            },
        ) => {
            let adapter = sql_adapter(*warehouse);
            let one_database = match (&table.database, &other.database) {
                (Some(database), Some(other_database)) => {
                    adapter.names_one_table(database, other_database)
                }
                (database, other_database) => database == other_database,
            };
            connection == other_connection
                && warehouse == other_warehouse
                && one_database
                && adapter.names_one_table(&table.schema, &other.schema)
                && adapter.names_one_table(&table.table, &other.table)
        }
        _ => false,
    }
}

/// A destination a sink claimed on a target: the target, the place, and the model, sink and model file claiming it.
pub(crate) type SinkClaim = (String, DestinationPlace, (String, String, String));

/// The claim `owner` (model, sink, model file) makes on `place` on `target`, or the error naming both sinks when one in `claimed` already writes that destination there.
pub(crate) fn sink_claim(
    claimed: &[SinkClaim],
    (target, place): (String, DestinationPlace),
    (name, sink, path): (&str, &str, &str),
) -> Result<SinkClaim, String> {
    match claimed
        .iter()
        .find(|(claim, other, _)| *claim == target && one_destination(other, &place))
    {
        Some((_, _, (model, other_sink, other))) => Err(format!(
            "{path}: model {name} sink '{sink}' on target {target} delivers to {}, as model \
             {model} sink '{other_sink}' ({other}) does, and two sinks never write one \
             destination; give each sink its own table",
            place_label(&place)
        )),
        None => Ok((
            target,
            place,
            (name.to_owned(), sink.to_owned(), path.to_owned()),
        )),
    }
}

/// `place` as a sink's errors name it: a warehouse table after its connection, as `connection.schema.table`, or a files folder's path or URL.
pub(crate) fn place_label(place: &DestinationPlace) -> String {
    match place {
        DestinationPlace::Warehouse { connection, .. } => format!("{connection}.{place}"),
        DestinationPlace::Files { .. } => place.to_string(),
    }
}

/// The warehouse the project's models are in, which their sinks read them through, or the error naming `model`, the first with a sink, at `path`, when SQLLoad can't read that warehouse.
pub(crate) fn model_warehouse(
    config: &ProjectConfiguration<'_, '_>,
    (model, path): (&str, &str),
) -> PyResult<(Warehouse, bool)> {
    let adapter: String =
        resolve_effective_adapter_name(config.project_config, config.local_config)?
            .str()?
            .to_string();
    load_warehouse(&adapter).map_err(|_| {
        new_error(
            config.project_dir.py(),
            ErrorId::CompileInput,
            &format!(
                "{path}: model {model} has sinks, but SQLLoad can't read a {adapter} \
                 warehouse's tables yet, so a {adapter} project can't use sinks"
            ),
            (None, None),
        )
    })
}
