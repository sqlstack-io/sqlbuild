//! A type spelling as a dialect's warehouse names it, when it is one of the warehouse's own types.

use crate::analysis_route::_helpers::dialects::clickhouse_types::clickhouse_type;
use crate::analysis_route::constants::{ARRAY_SUFFIX, CLICKHOUSE_DIALECT, DIALECT_TYPE_NAMES};

/// `spelling` as `dialect`'s warehouse names the type, or `None` when it doesn't know it: ClickHouse's as `toTypeName` reads it, so an alias such as `TIMESTAMP` is `DateTime`; others as written, known by base name.
#[must_use]
pub fn dialect_type_name(dialect: &str, spelling: &str) -> Option<String> {
    if dialect == CLICKHOUSE_DIALECT {
        return clickhouse_type(spelling);
    }
    let base: String = base_name(spelling);
    DIALECT_TYPE_NAMES
        .iter()
        .find(|(name, _)| *name == dialect)
        .is_some_and(|(_, names)| names.contains(&base.as_str()))
        .then(|| spelling.trim().to_owned())
}

/// The upper-cased words before a type's arguments (`(`, `<`) and array suffixes.
fn base_name(spelling: &str) -> String {
    let mut text: &str = spelling.trim();
    while let Some(element) = text.strip_suffix(ARRAY_SUFFIX) {
        text = element.trim_end();
    }
    let end: usize = text.find(['(', '<']).unwrap_or(text.len());
    text[..end]
        .split_whitespace()
        .collect::<Vec<&str>>()
        .join(" ")
        .to_ascii_uppercase()
}
