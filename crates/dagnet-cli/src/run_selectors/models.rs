use std::collections::BTreeMap;

use serde_json::Value as Json;

/// The settings a past run recorded, by setting name, with its cursor window in place of any cursor flags; a command that selects from the run starts from them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PastRunSettings {
    /// The run the typed ID names, in full.
    pub run_id: String,
    pub settings: BTreeMap<String, Json>,
}
