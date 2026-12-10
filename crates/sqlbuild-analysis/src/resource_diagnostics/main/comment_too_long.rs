//! The message of a description too long for the warehouse to keep as a comment.

use crate::resource_diagnostics::constants::{
    BIGQUERY_ADAPTER, BIGQUERY_COLUMN_DESCRIPTION_CHARACTERS, BIGQUERY_TABLE_DESCRIPTION_CHARACTERS,
};

/// Why `adapter` would refuse `text` as the comment of `(kind, name)`, or of its `column`, if it would.
///
/// Only BigQuery documents a limit; it counts characters, not bytes.
#[must_use]
pub fn comment_too_long(
    adapter: Option<&str>,
    (kind, name): (&str, &str),
    column: Option<&str>,
    text: &str,
) -> Option<String> {
    if adapter != Some(BIGQUERY_ADAPTER) {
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
