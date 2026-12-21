//! Whether a model sink chooses how SQLLoad writes its table.

use sqlload::loader::models::{DestinationPlace, ResolvedDestination};
use sqlload::project::models::ProjectConfig;

use crate::model_sinks::models::ModelSinkDeclaration;

/// Why SQLLoad can't plan `sink`'s table as `project` reads it: its sinks entry sets no `write_strategy`, and SQLLoad doesn't choose one, so compile refuses it with the line to add rather than the build's delivery failing; `None` when it sets one. A sink writing a files folder, which takes no merge, is told the strategies a folder takes.
pub(crate) fn strategy_problem(
    project: &ProjectConfig,
    sink: &ModelSinkDeclaration,
    places: &[ResolvedDestination],
) -> Option<String> {
    let source = project.sources.get(&sink.model)?;
    let table = source.tables.get(&sink.model)?;
    let (own, defaults) = (&table.settings, &source.defaults);
    if own.write_strategy.is_some() || defaults.write_strategy.is_some() {
        return None;
    }
    let cursor = own.cursor_column.is_some() || defaults.cursor_column.is_some();
    let folder = places
        .iter()
        .any(|found| matches!(found.place, DestinationPlace::Files { .. }));
    let (suggested, alternatives) = match (cursor, folder) {
        (false, false) => (
            "write_strategy replace",
            "append, or merge with a unique_key",
        ),
        (false, true) => ("write_strategy replace", "append"),
        (true, false) => (
            "write_strategy merge, unique_key [the key columns]",
            "delete_insert or append, which can load a row updated since an earlier load again beside its old version",
        ),
        (true, true) => (
            "write_strategy delete_insert",
            "append, which can load a row updated since an earlier load again beside its old version",
        ),
    };
    Some(format!(
        "the MODEL header's sinks entry `to {}` sets no write_strategy, and SQLLoad doesn't choose one. Fix: add {suggested} to it; or choose {alternatives}",
        sink.sink
    ))
}
