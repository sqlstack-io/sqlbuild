//! The model sinks each configured target sets.

use std::collections::BTreeMap;

/// One configured target's model sinks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SinkTarget {
    /// The file that defines the target, where a missing sink is added.
    pub file: String,
    /// Each sink `[targets.<target>.sinks]` names: whether it is on, and the file that decides that.
    pub sinks: BTreeMap<String, (bool, String)>,
}

/// One entry of a model's `sinks`: the sink it names, the targets it lists, and whether the model's full refresh reloads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelSinkEntry {
    pub sink: String,
    /// The targets `targets` lists; `None` delivers on every target.
    pub targets: Option<Vec<String>>,
    /// `full_refresh`, true unless the entry sets it false.
    pub full_refresh: bool,
    /// Whether a run's cursor window bounds it: it sets `cursor_column` with `write_strategy` delete_insert.
    pub windowed: bool,
}
