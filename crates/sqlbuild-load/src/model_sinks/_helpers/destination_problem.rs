//! What a DuckDB or MotherDuck sink can't do through the session SQLBuild's own DuckDB opens for it.

use sqlload::project::main::motherduck_path::motherduck_path;
use sqlload::project::models::ConnectionConfig;

use crate::model_sinks::_helpers::hidden_token::hidden_token;
use crate::model_sinks::constants::{
    DATABASE, DUCKDB_MEMORY_DATABASE, EXTERNAL_STAGE, LOAD_METHOD, LOAD_METHOD_TYPE,
    MOTHERDUCK_PREFIX,
};
use crate::model_sinks::models::ModelSinkDeclaration;

/// SQLLoad's message when `name`, the DuckDB or MotherDuck connection in `connections` a sink writes into, isn't one of SQLLoad's connections of its kind, such as one setting a key SQLLoad doesn't know or a DuckDB one naming no database.
pub(crate) fn connection_problem(connections: &toml::Table, name: &str) -> Option<String> {
    let connection: toml::Value = connections.get(name)?.clone();
    connection
        .try_into::<ConnectionConfig>()
        .err()
        .map(|error| format!("[connections.{name}] {}", error.message()))
}

/// Why `sink` can't write into `name`, the DuckDB or MotherDuck connection in `connections` its target loads into (MotherDuck's when `motherduck`): the connection picks the file or database, so the target names none; a DuckDB one lives in a file, never only in memory; a MotherDuck one names its database as `md:` or bare and sends rows from this machine, and isn't supported yet.
pub(crate) fn destination_problem(
    connections: &toml::Table,
    sink: &ModelSinkDeclaration,
    (name, motherduck): (&str, bool),
) -> Option<String> {
    let place: String = format!("[targets.{}]", sink.sink);
    let connection: &toml::Value = connections.get(name)?;
    let database: Option<&str> = connection.get(DATABASE).and_then(toml::Value::as_str);
    if sink.target_keys.contains_key(DATABASE) {
        return Some(format!(
            "{place} sets database, but the connection picks the file a sink writes: drop \
             database here and set database in [connections.{name}]"
        ));
    }
    if !motherduck {
        if database.is_some_and(|database| motherduck_path(database).prefixed) {
            return Some(unsupported_motherduck(&place, name));
        }
        return database
            .filter(|database| database.starts_with(DUCKDB_MEMORY_DATABASE))
            .map(|_| {
                format!(
                    "{place} loads into connection '{name}', an in-memory DuckDB database, so its \
                     table would vanish when the build ends: point database in \
                     [connections.{name}] at a file, such as \"{name}.duckdb\""
                )
            });
    }
    let Some((database, path)) = database
        .map(|database| (database, motherduck_path(database)))
        .filter(|(_, path)| path.name.is_some())
    else {
        return Some(format!(
            "{place} loads into MotherDuck, which attaches every database in the account: name \
             the database in [connections.{name}]"
        ));
    };
    if path.prefixed && !database.starts_with(MOTHERDUCK_PREFIX) {
        let options: String = match path.options {
            "" => String::new(),
            options => format!("?{}", hidden_token(options)),
        };
        let written: &str = database.split_once('?').map_or(database, |(head, _)| head);
        return Some(format!(
            "[connections.{name}] database {:?} has a prefix SQLBuild's MotherDuck \
             connection doesn't open: write it as \"{MOTHERDUCK_PREFIX}{}{options}\"",
            format!("{written}{options}"),
            path.name.unwrap_or_default()
        ));
    }
    let stage: bool = connection
        .get(LOAD_METHOD)
        .and_then(|method| method.get(LOAD_METHOD_TYPE))
        .and_then(toml::Value::as_str)
        == Some(EXTERNAL_STAGE);
    if stage {
        return Some(format!(
            "{place} loads into connection '{name}' with load_method external_stage, which a sink \
             can't take: it writes through SQLBuild's own DuckDB, which sends rows from this \
             machine; drop load_method from [connections.{name}]"
        ));
    }
    Some(unsupported_motherduck(&place, name))
}

/// The refusal of a sink at `place` into `name`, a connection that reaches MotherDuck.
fn unsupported_motherduck(place: &str, name: &str) -> String {
    format!(
        "{place} loads into connection '{name}', but sinks into MotherDuck connections aren't \
         supported yet; deliver the model to another destination"
    )
}
