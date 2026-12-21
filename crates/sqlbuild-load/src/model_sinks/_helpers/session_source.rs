//! The source a model sink reads: the model's table through the build's warehouse session.

use std::collections::BTreeMap;
use std::sync::Arc;

use sqlload::adapters::session::models::SessionConnection;
use sqlload::column_types::models::Warehouse;

use crate::literal_settings::main::literal_settings::literal_settings;
use crate::loads::models::UnopenedWarehouse;
use crate::model_sinks::constants::{
    CONNECTION, KIND, MODEL_SESSION, SESSION_KIND, SQL, TABLE_NAME, TABLES,
};
use crate::model_sinks::models::ModelSinkDeclaration;

/// `sink`'s model as a `session` source reading through the model's warehouse, whose one table, the rows of `sql`, is written to the sink's table with the model's table and write keys.
pub(crate) fn session_source(sink: &ModelSinkDeclaration, sql: &str) -> toml::Table {
    let mut table = sink.settings.clone();
    table.insert(TABLE_NAME.to_owned(), sink.table.clone().into());
    table.insert(SQL.to_owned(), sql.into());
    let mut tables = toml::Table::new();
    tables.insert(sink.model.clone(), toml::Value::Table(table));
    let mut source = toml::Table::new();
    source.insert(KIND.to_owned(), SESSION_KIND.into());
    source.insert(CONNECTION.to_owned(), MODEL_SESSION.into());
    source.insert(
        TABLES.to_owned(),
        literal_settings(toml::Value::Table(tables)),
    );
    source
}

/// The model's warehouse as a session that is never opened, which the check attaches since it never runs the source's query, and `destination`, the DuckDB or MotherDuck connection the sink writes into (by name, and whether it is MotherDuck's), as one too, writing into its own database.
pub(crate) fn unopened_sessions(
    sink: &ModelSinkDeclaration,
    destination: Option<(String, bool)>,
) -> BTreeMap<String, SessionConnection> {
    let unopened = |(warehouse, motherduck): (Warehouse, bool)| SessionConnection {
        warehouse,
        motherduck,
        database: None,
        caller: Arc::new(UnopenedWarehouse),
        options: serde_json::Map::new(),
    };
    let mut sessions = BTreeMap::from([(MODEL_SESSION.to_owned(), unopened(sink.warehouse))]);
    if let Some((name, motherduck)) = destination {
        sessions.insert(name, unopened((Warehouse::DuckDb, motherduck)));
    }
    sessions
}

/// SQLLoad's message about the sink's target and the model's source, naming where SQLBuild declares them instead: the target's sink table, the MODEL header's sinks entry, and the model's warehouse for the session it reads through.
pub(crate) fn sink_message(sink: &ModelSinkDeclaration, message: &str) -> String {
    let declared: String = format!("targets.{}.sinks.{}", sink.target, sink.sink);
    let entry: String = format!("the MODEL header's sinks entry `to {}`", sink.sink);
    let model = &sink.model;
    message
        .trim_end()
        .replace(
            &format!("[targets.{}]", sink.sink),
            &format!("[{declared}]"),
        )
        .replace(&format!("`targets.{}", sink.sink), &format!("`{declared}"))
        .replace(&format!("[sources.{model}.tables.\"{model}\"]"), &entry)
        .replace(&format!("`sources.{model}.tables.{model}`"), &entry)
        .replace(
            &format!("[sources.{model}] connection \"{MODEL_SESSION}\""),
            "the model's warehouse",
        )
        .replace(&format!("[sources.{model}]"), &entry)
}
