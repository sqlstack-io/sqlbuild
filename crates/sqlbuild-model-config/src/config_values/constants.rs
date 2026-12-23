//! Python's literal spellings of the plain config values.

use crate::config_values::models::KeyedWriteKeys;

pub(crate) const NONE_TEXT: &str = "None";
pub(crate) const TRUE_TEXT: &str = "True";
pub(crate) const FALSE_TEXT: &str = "False";
pub(crate) const TAGS_KEY: &str = "tags";
pub(crate) const ROW_DIFF_EXCLUDE_COLUMNS_KEY: &str = "row_diff_exclude_columns";
pub(crate) const ROW_DIFF_TOLERANCES_KEY: &str = "row_diff_tolerances";
/// The two repeated-key settings; a layer that sets one drops the other from the layers below.
pub(crate) const REPEATED_KEY_SETTINGS: [&str; 2] = ["newest_by", "on_duplicate_keys"];
/// The keyed incremental writes the repeated-key settings govern: a merge, or a delete_insert by `unique_key` outside microbatch.
pub(crate) const KEYED_WRITE_KEYS: KeyedWriteKeys = KeyedWriteKeys {
    materialized: ("materialized", "incremental"),
    mode: ("incremental_mode", "microbatch"),
    strategy: "incremental_strategy",
    merge: "merge",
    delete_insert: "delete_insert",
    unique_key: "unique_key",
};
/// The `row_diff_tolerances` sections merged one level deeper than the rest.
pub(crate) const AUDIT_OVERRIDE_SECTIONS: [&str; 2] = ["by_type", "by_column"];
pub(crate) const EXPECTED_TEXT: &str = "a string";
pub(crate) const EXPECTED_FLAG: &str = "a boolean";
pub(crate) const EXPECTED_TEXTS: &str = "a list or tuple of strings";
pub(crate) const EXPECTED_INTEGER: &str = "an integer";
pub(crate) const EXPECTED_CURSOR_BOUND: &str = "a string, integer, date, or datetime";
