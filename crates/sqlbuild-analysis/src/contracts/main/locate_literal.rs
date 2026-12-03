//! Where a string literal of a query sits in the file that holds the query.

use crate::contracts::_helpers::enum_literals::literal_location;
use crate::contracts::models::LiteralLocation;

/// The first select-list string literal with text `value` in `query`, located in `authored`, the whole file, at the first copy of `query` from byte `from`.
#[must_use]
pub fn locate_literal(
    (authored, from, query): (&str, usize, &str),
    value: &str,
    dialect: &str,
) -> Option<LiteralLocation> {
    literal_location((authored, from, query), value, dialect)
}
