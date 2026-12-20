//! What a DuckDB or MotherDuck sink can't do through the session SQLBuild's own DuckDB opens for it.

use sqlload::project::main::motherduck_path::motherduck_path;

use crate::model_sinks::constants::{
    DATABASE, DUCKDB_MEMORY_DATABASE, EXTERNAL_STAGE, LOAD_METHOD, LOAD_METHOD_TYPE,
};
use crate::model_sinks::models::ModelSinkDeclaration;

/// Why `sink` can't write into `name`, the DuckDB or MotherDuck connection in `connections` its target loads into (MotherDuck's when `motherduck`): the session writes into the connection's own database, so the target names none; a DuckDB one lives in a file, never only in memory; a MotherDuck one names its database and sends rows from this machine.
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
            "{place} loads into connection '{name}', which a sink writes through SQLBuild's own \
             DuckDB, into the connection's database: drop database and name the database in \
             [connections.{name}]"
        ));
    }
    if !motherduck {
        return database
            .filter(|database| database.starts_with(DUCKDB_MEMORY_DATABASE))
            .map(|_| {
                format!(
                    "{place} loads into connection '{name}', an in-memory DuckDB database that a \
                     sink's table would not outlive: set database in [connections.{name}] to a \
                     DuckDB file"
                )
            });
    }
    if database
        .and_then(|database| motherduck_path(database).name)
        .is_none()
    {
        return Some(format!(
            "{place} loads into MotherDuck, which attaches every database in the account: name \
             the database in [connections.{name}]"
        ));
    }
    let stage: bool = connection
        .get(LOAD_METHOD)
        .and_then(|method| method.get(LOAD_METHOD_TYPE))
        .and_then(toml::Value::as_str)
        == Some(EXTERNAL_STAGE);
    stage.then(|| {
        format!(
            "{place} loads into connection '{name}' with load_method external_stage, which a sink \
             can't take: it writes through SQLBuild's own DuckDB, which sends rows from this \
             machine; drop load_method from [connections.{name}]"
        )
    })
}
