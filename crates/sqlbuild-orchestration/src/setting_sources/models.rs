//! Where each of a command's settings came from when it starts from a past run's.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One of a command's settings, or one of its vars, and where its value came from when the command starts from a past run's settings: the run's own value when the two are equal, otherwise the command line's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SettingSource {
    /// The setting's name, such as `full_refresh`.
    pub setting: String,
    /// The var, when the row is one of `vars`' keys; the command line's vars merge into the run's key by key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub var: Option<String>,
    /// What the command runs with; null when a flag the command line gives replaces the run's setting.
    pub value: Option<Value>,
    /// The past run the command starts from.
    pub run: String,
    /// What that run had; null when the command line adds the setting.
    pub run_value: Option<Value>,
}
