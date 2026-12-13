//! The message of a description too long for the warehouse to keep as a comment.

use crate::resource_diagnostics::constants::{
    BIGQUERY_COLUMN_DESCRIPTION_CHARACTERS, BIGQUERY_TABLE_DESCRIPTION_CHARACTERS,
    SQLSERVER_ADAPTER, SQLSERVER_PROPERTY_UNITS,
};
use crate::resource_diagnostics::main::limits_comment_length::limits_comment_length;

/// Why `adapter` would refuse `text` as the comment of `(kind, name)` or its `column`; BigQuery's limits count characters, SQL Server's UTF-16 code units.
#[must_use]
pub fn comment_too_long(
    adapter: Option<&str>,
    (kind, name): (&str, &str),
    column: Option<&str>,
    text: &str,
) -> Option<String> {
    let adapter: &str = adapter.filter(|adapter| limits_comment_length(adapter))?;
    let owner: String = match column {
        Some(column) => format!("{kind} '{name}' column '{column}'"),
        None => format!("{kind} '{name}'"),
    };
    if adapter == SQLSERVER_ADAPTER {
        let units: usize = text.encode_utf16().count();
        return (units > SQLSERVER_PROPERTY_UNITS).then(|| {
            format!(
                "{owner} description is {units} UTF-16 code units; SQL Server keeps an \
                 MS_Description of at most {SQLSERVER_PROPERTY_UNITS}"
            )
        });
    }
    let (limit, of) = match column {
        Some(_) => (BIGQUERY_COLUMN_DESCRIPTION_CHARACTERS, "column"),
        None => (BIGQUERY_TABLE_DESCRIPTION_CHARACTERS, "table"),
    };
    let characters: usize = text.chars().count();
    if characters <= limit {
        return None;
    }
    Some(format!(
        "{owner} description is {characters} characters; BigQuery keeps a {of} description of \
         at most {limit}"
    ))
}
