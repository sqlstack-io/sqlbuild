use serde_json::Value;

/// A past run's recorded settings, the settings a command runs with, and each source as the API serializes it.
pub(super) struct SettingSourcesTestCase {
    pub(super) description: &'static str,
    pub(super) recorded: Value,
    pub(super) settings: Value,
    pub(super) expected_sources: Value,
}
