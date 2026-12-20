use serde::{Deserialize, Serialize};

/// A person's UI preferences; one they never set holds its default.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PersonPreferences {
    /// Whether job graphs draw their jobs by folder; off by default.
    pub job_graph_folders: bool,
}

/// One stored preference of one person.
#[derive(Debug, Deserialize)]
pub(crate) struct PreferenceRow {
    pub(crate) preference_key: String,
    pub(crate) value: String,
}

/// A new value for one preference.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PreferenceUpdate {
    pub value: bool,
}
