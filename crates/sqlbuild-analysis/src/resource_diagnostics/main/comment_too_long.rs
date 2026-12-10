//! The message of a description too long for the warehouse to keep as a comment.

use crate::resource_diagnostics::constants::{
    BIGQUERY_COLUMN_DESCRIPTION_CHARACTERS, BIGQUERY_TABLE_DESCRIPTION_CHARACTERS,
};
use crate::resource_diagnostics::main::limits_comment_length::limits_comment_length;

/// Why `adapter` would refuse `text` as the comment of `(kind, name)` or its `column`; BigQuery's limits count characters.
#[must_use]
pub fn comment_too_long(
    adapter: Option<&str>,
    (kind, name): (&str, &str),
    column: Option<&str>,
    text: &str,
) -> Option<String> {
    if !adapter.is_some_and(limits_comment_length) {
        return None;
    }
    let (limit, of) = match column {
        Some(_) => (BIGQUERY_COLUMN_DESCRIPTION_CHARACTERS, "column"),
        None => (BIGQUERY_TABLE_DESCRIPTION_CHARACTERS, "table"),
    };
    let characters: usize = text.chars().count();
    if characters <= limit {
        return None;
    }
    let owner: String = match column {
        Some(column) => format!("{kind} '{name}' column '{column}'"),
        None => format!("{kind} '{name}'"),
    };
    Some(format!(
        "{owner} description is {characters} characters; BigQuery keeps a {of} description of \
         at most {limit}"
    ))
}
