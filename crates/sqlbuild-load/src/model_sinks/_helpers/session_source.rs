//! The source a model sink reads: the model's table through the build's warehouse session.

use std::collections::BTreeMap;
use std::sync::Arc;

use sqlload::adapters::session::models::SessionConnection;

use crate::literal_settings::main::literal_settings::literal_settings;
use crate::loads::_helpers::project::UnopenedWarehouse;
use crate::model_sinks::constants::{
    CONNECTION, KIND, MODEL_SESSION, SESSION_KIND, SQL, TABLE_NAME, TABLES,
};
use crate::model_sinks::models::ModelSinkDeclaration;

/// `sink`'s model as a `session` source reading through the model's warehouse, attached as a session that is never opened, whose one table, the model's rows, is written to the sink's table with the model's table and write keys; the check never runs its query.
pub(crate) fn session_source(
    sink: &ModelSinkDeclaration,
) -> (toml::Table, BTreeMap<String, SessionConnection>) {
    let mut table = sink.settings.clone();
    table.insert(TABLE_NAME.to_owned(), sink.table.clone().into());
    table.insert(
        SQL.to_owned(),
        format!("SELECT * FROM {}", sink.model).into(),
    );
    let mut tables = toml::Table::new();
    tables.insert(sink.model.clone(), toml::Value::Table(table));
    let mut source = toml::Table::new();
    source.insert(KIND.to_owned(), SESSION_KIND.into());
    source.insert(CONNECTION.to_owned(), MODEL_SESSION.into());
    source.insert(
        TABLES.to_owned(),
        literal_settings(toml::Value::Table(tables)),
    );
    let (warehouse, motherduck) = sink.warehouse;
    let sessions = BTreeMap::from([(
        MODEL_SESSION.to_owned(),
        SessionConnection {
            warehouse,
            motherduck,
            database: None,
            caller: Arc::new(UnopenedWarehouse),
            options: serde_json::Map::new(),
        },
    )]);
    (source, sessions)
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
