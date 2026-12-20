//! The DuckDB or MotherDuck connection a model sink writes into, which SQLBuild opens with its own DuckDB.

use crate::model_sinks::constants::{CONNECTION, DUCKDB_KIND, KIND, MOTHERDUCK_KIND};
use crate::model_sinks::models::ModelSinkDeclaration;

/// The name of the connection in `connections` that `sink`'s target loads into, and whether it is MotherDuck's, when it is a DuckDB or MotherDuck one: SQLLoad writes it through a session of that name, opened by SQLBuild's own DuckDB, rather than through a DuckDB of its own; `None` for any other connection.
pub fn duckdb_destination(
    connections: &toml::Table,
    sink: &ModelSinkDeclaration,
) -> Option<(String, bool)> {
    let name: &str = sink.target_keys.get(CONNECTION)?.as_str()?;
    match connections.get(name)?.get(KIND)?.as_str()? {
        DUCKDB_KIND => Some((name.to_owned(), false)),
        MOTHERDUCK_KIND => Some((name.to_owned(), true)),
        _ => None,
    }
}
