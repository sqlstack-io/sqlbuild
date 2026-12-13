use serde_json::Value;

/// A past run's recorded settings, the settings a command runs with, and each row's setting, var, value and run's value.
pub(super) struct SettingSourcesTestCase {
    pub(super) description: &'static str,
    pub(super) recorded: Value,
    pub(super) settings: Value,
    pub(super) expected_rows: Vec<(&'static str, Option<&'static str>, Option<Value>, Option<Value>)>,
}
