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
