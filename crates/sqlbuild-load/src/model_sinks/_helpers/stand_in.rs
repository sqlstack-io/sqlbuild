//! The source a model sink's table is checked under.

use sqlload::python_sources::models::PythonSource;

use crate::model_sinks::constants::{
    PYTHON_CURSOR_REASON, SINK_CURSOR_REASON, STAND_IN_MODULE, TABLE_NAME, TABLES,
};
use crate::model_sinks::models::ModelSinkDeclaration;

/// `sink`'s table as the one table of a Python source, so SQLLoad checks its table and write keys without reading anything: SQLLoad 0.107.0 has no source that reads through its caller's session, as a sink reads the model's table, and a Python source needs no connection of its own; a later pin switches this to the session source.
pub(crate) fn stand_in_source(sink: &ModelSinkDeclaration) -> Result<PythonSource, String> {
    let mut settings = serde_json::Map::new();
    settings.insert(TABLE_NAME.to_owned(), sink.table.clone().into());
    let mut tables = serde_json::Map::new();
    tables.insert(
        sink.table.clone(),
        serde_json::to_value(&sink.settings).map_err(|error| error.to_string())?,
    );
    settings.insert(TABLES.to_owned(), serde_json::Value::Object(tables));
    Ok(PythonSource::new(
        sink.model.clone(),
        STAND_IN_MODULE,
        settings,
    ))
}

/// SQLLoad's message about the sink's target and the stand-in source's table, naming where SQLBuild declares them instead; SQLLoad names the table by its key, the sink's table, or by the source, the model.
pub(crate) fn sink_message(sink: &ModelSinkDeclaration, message: &str) -> String {
    let declared: String = format!("targets.{}.sinks.{}", sink.target, sink.sink);
    let mut text: String = message
        .trim_end()
        .replace(
            &format!("[targets.{}]", sink.sink),
            &format!("[{declared}]"),
        )
        .replace(&format!("`targets.{}", sink.sink), &format!("`{declared}"))
        .replace(
            &format!("`sources.{}.tables.{}`", sink.model, sink.table),
            &format!("the MODEL header's sinks entry `to {}`", sink.sink),
        );
    text = text.replace(PYTHON_CURSOR_REASON, SINK_CURSOR_REASON);
    for (kind, name) in [
        ("table", &sink.table),
        ("table", &sink.model),
        ("source", &sink.model),
    ] {
        let place: String = format!("Python {kind} {name} ({STAND_IN_MODULE})");
        text = text
            .replace(&format!("{place}: "), "")
            .replace(&format!(" in {place}"), "")
            .replace(&place, &format!("model {}", sink.model));
    }
    text
}
