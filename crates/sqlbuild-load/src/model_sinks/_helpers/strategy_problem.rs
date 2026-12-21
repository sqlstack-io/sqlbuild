//! Whether a model sink chooses how SQLLoad writes its table.

use sqlload::project::models::ProjectConfig;

use crate::model_sinks::models::ModelSinkDeclaration;

/// Why SQLLoad can't plan `sink`'s table as `project` reads it: its sinks entry sets no `write_strategy`, and SQLLoad doesn't choose one, so compile refuses it with the line to add rather than the build's delivery failing; `None` when it sets one.
pub(crate) fn strategy_problem(project: &ProjectConfig, sink: &ModelSinkDeclaration) -> Option<String> {
    let source = project.sources.get(&sink.model)?;
    let table = source.tables.get(&sink.model)?;
    let (own, defaults) = (&table.settings, &source.defaults);
    if own.write_strategy.is_some() || defaults.write_strategy.is_some() {
        return None;
    }
    let cursor = own.cursor_column.is_some() || defaults.cursor_column.is_some();
    let (suggested, alternatives) = match cursor {
        false => ("write_strategy replace", "append, or merge with a unique_key"),
        true => (
            "write_strategy merge, unique_key [the key columns]",
            "delete_insert or append, which can load a row updated since an earlier load again beside its old version",
        ),
    };
    Some(format!(
        "the MODEL header's sinks entry `to {}` sets no write_strategy, and SQLLoad doesn't choose one. Fix: add {suggested} to it; or choose {alternatives}",
        sink.sink
    ))
}
