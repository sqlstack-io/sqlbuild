//! The error for a target warehouse group under an adapter without session warehouses.

use crate::project::_helpers::help::{Setting, SettingValue, setting_note};

/// The message and help naming `[<section>] <key> = <value>` in `file_name`: a named warehouse (`section` `targets.<t>.warehouses`) or a command group's (`section` `targets.<t>`), which an adapter without session warehouses can't use.
#[must_use]
pub fn unsupported_target_warehouse(
    (file_path, file_name): (&str, &str),
    adapter_name: &str,
    (section, key, value): (&str, &str, &str),
) -> (String, String) {
    let note: String = setting_note(&Setting {
        file_name,
        section,
        key,
        value: SettingValue::Text(value),
    });
    (
        format!(
            "{file_path} [{section}] sets {key}, but the '{adapter_name}' adapter has no warehouse to select; {note}"
        ),
        format!(
            "remove {key} from [{section}] in {file_name}; named warehouses need an adapter with a session warehouse, such as snowflake or an adapter extending it"
        ),
    )
}
