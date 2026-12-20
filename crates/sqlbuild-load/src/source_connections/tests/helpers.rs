use crate::source_connections::main::source_connections::source_connections;
use crate::source_connections::models::TemplatedSetting;

/// The names of the connections `text` reads as, its `templated` settings of `lake` each `(key, template, resolved)`, or SQLLoad's message.
pub(super) fn read_templated(
    text: &str,
    templated: &[(&str, &str, bool)],
) -> Result<Vec<String>, String> {
    let table: toml::Table = toml::from_str(text).expect("test TOML");
    let templated: Vec<TemplatedSetting> = templated
        .iter()
        .map(|(key, template, resolved)| TemplatedSetting {
            connection: "lake".to_owned(),
            key: (*key).to_owned(),
            template: (*template).to_owned(),
            resolved: *resolved,
        })
        .collect();
    source_connections(table, &templated).map(|connections| connections.into_keys().collect())
}
